//! Task: port cJSONUtils_ApplyPatches / cJSONUtils_ApplyPatchesCaseSensitive in cJSON_Utils.c (RFC 6902).
//! Safe Rust only. Change only this file.
//!
//! Branch for branch after cJSON 1.7.18's apply_patch() and its helpers: the status codes
//! (0 success, 1 malformed patches or a failed test, 2 no string "path", 3 invalid "op",
//! 4 no "from", 5 "from" points nowhere, 7 no "value", 9 no place to add, 10 insert past
//! the end, 11 bad array index, 13 nothing to detach), the document left half-patched when
//! a patch fails, the in-place ~0/~1 decoding of the last path segment (with the exact
//! quirks of decode_pointer_inplace, including its `decoded_string[1] = '/'` write and
//! its early return without a terminator), the detach that ignores the case flag for
//! object members, and the object sorting the "test" operation's compare_json() performs
//! on the document.
//!
//! One C state has no representation here: removing the root (an empty "path" with
//! "remove") overwrites the document with a cJSON_Invalid item, which the protected dump
//! format prints as "x" and `Json` has no variant for. Such a case cannot be answered
//! byte for byte; the port tracks the invalid root internally (so later patches see it,
//! as in C) and answers with a panic instead of a wrong value.

use crate::json::{valueint, Json};
use crate::object_item::get_object_item;
use crate::pointer::get_pointer as get_pointer_json;
use crate::sort::sort_object;

/// The six operations decode_patch_operation() knows; anything else is INVALID.
#[derive(PartialEq)]
enum Op {
    Add,
    Remove,
    Replace,
    Move,
    Copy,
    Test,
}

/// The document while patches run. C's root can be overwritten with a cJSON_Invalid item
/// (remove with an empty path); that state is tracked so later patches behave as in C,
/// but it cannot be written back into a `Json`.
enum Doc {
    Valid(Json),
    Invalid,
}

/// A C string ends at its first NUL byte.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

/// DBL_EPSILON, exactly: 2^-52.
const DBL_EPSILON: f64 = f64::from_bits(0x3cb0_0000_0000_0000);

/// cJSON_Utils.c's compare_double(): |a - b| <= max(|a|, |b|) * DBL_EPSILON.
fn compare_double(a: f64, b: f64) -> bool {
    let fabs_a = if a < 0.0 { -a } else { a };
    let fabs_b = if b < 0.0 { -b } else { b };
    let max_val = if fabs_a > fabs_b { fabs_a } else { fabs_b };
    let diff = a - b;
    let diff = if diff < 0.0 { -diff } else { diff };
    diff <= max_val * DBL_EPSILON
}

/// Two keys as C compares them: strcmp over the bytes up to the first NUL, or the same
/// with tolower on every byte (case_insensitive_strcmp).
fn keys_equal(a: &[u8], b: &[u8], case_sensitive: bool) -> bool {
    let (a, b) = (c_str(a), c_str(b));
    if case_sensitive {
        a == b
    } else {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
    }
}

/// decode_array_index_from_pointer() (cJSON_Utils.c), including its loop condition
/// `pointer[0] <= '9'` (a bug: once the first byte is a digit, every byte >= '0' is
/// consumed) and the size_t wrap-around of the accumulation.
fn decode_array_index(pointer: &[u8]) -> Option<usize> {
    // pointer[1] past the end reads the NUL.
    let next = pointer.get(1).copied().unwrap_or(0);
    if pointer.first() == Some(&b'0') && next != 0 && next != b'/' {
        // leading zeroes are not permitted
        return None;
    }

    let mut parsed: usize = 0;
    let mut position = 0;
    while position < pointer.len() && pointer[position] >= b'0' && pointer[0] <= b'9' {
        parsed = parsed.wrapping_mul(10).wrapping_add((pointer[position] - b'0') as usize);
        position += 1;
    }

    let end = if position < pointer.len() { pointer[position] } else { 0 };
    if end != 0 && end != b'/' {
        return None;
    }

    Some(parsed)
}

/// compare_pointers() (cJSON_Utils.c): compare one path token of `name` (an object key)
/// with `pointer`, honouring the ~0 (~) and ~1 (/) escapes and the case flag.
fn compare_pointers(name: &[u8], pointer: &[u8], case_sensitive: bool) -> bool {
    let name = c_str(name);
    let mut ni = 0;
    let mut pi = 0;

    // compare until the name ends, the pointer ends, or the next '/'
    loop {
        let n = if ni < name.len() { name[ni] } else { 0 };
        let p = if pi < pointer.len() { pointer[pi] } else { 0 };
        if n == 0 || p == 0 || p == b'/' {
            break;
        }

        if p == b'~' {
            // check for escaped '~' (~0) and '/' (~1); pointer[pi+1] past the end is the NUL
            let p1 = pointer.get(pi + 1).copied().unwrap_or(0);
            if !((p1 == b'0' && n == b'~') || (p1 == b'1' && n == b'/')) {
                // invalid escape sequence or wrong character in the name
                return false;
            }
            pi += 1; // skip the escaped character
        } else if case_sensitive {
            if n != p {
                return false;
            }
        } else if n.to_ascii_lowercase() != p.to_ascii_lowercase() {
            return false;
        }

        ni += 1;
        pi += 1;
    }

    // one string has ended, the other not: the pointer may end at a '/' (next token)
    let p_done = pi >= pointer.len() || pointer[pi] == b'/';
    let n_done = ni >= name.len();
    if p_done != n_done {
        return false;
    }

    true
}

/// get_item_from_pointer() (cJSON_Utils.c), mutable: the value the JSON Pointer points
/// to, or None. Mirrors crate::pointer::get_pointer (the read-only cJSONUtils_GetPointer)
/// step for step, because apply_patch() adds to and detaches from what it finds.
fn get_pointer_mut<'a>(v: &'a mut Json, pointer: &[u8], case_sensitive: bool) -> Option<&'a mut Json> {
    let pointer = c_str(pointer);
    let mut current = v;
    let mut i = 0;

    // follow the path of the pointer
    while i < pointer.len() && pointer[i] == b'/' {
        i += 1;
        match current {
            Json::Array(items) => {
                let index = match decode_array_index(&pointer[i..]) {
                    Some(index) => index,
                    None => return None,
                };
                current = items.get_mut(index)?;
            }
            Json::Object(members) => {
                let pos = match members.iter().position(|(k, _)| compare_pointers(k, &pointer[i..], case_sensitive)) {
                    Some(pos) => pos,
                    None => return None,
                };
                current = &mut members[pos].1;
            }
            _ => return None,
        }

        // skip to the next path token or end of string
        while i < pointer.len() && pointer[i] != b'/' {
            i += 1;
        }
    }

    Some(current)
}

/// The same lookup through the document, which may be the unrepresentable invalid root.
fn find<'a>(doc: &'a mut Doc, pointer: &[u8], case_sensitive: bool) -> Option<&'a mut Json> {
    match doc {
        Doc::Valid(json) => get_pointer_mut(json, pointer, case_sensitive),
        Doc::Invalid => None,
    }
}

fn find_read<'a>(doc: &'a Doc, pointer: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    match doc {
        Doc::Valid(json) => get_pointer_json(json, pointer, case_sensitive),
        Doc::Invalid => None,
    }
}

/// decode_pointer_inplace() (cJSON_Utils.c), quirks and all: it unescapes ~0 to ~, but
/// for ~1 it writes `decoded_string[1] = '/'` (one past the write cursor, which in the
/// in-place buffer clobbers the escaped character or the one after it), never copies
/// ordinary bytes (they are already in place), and on an invalid escape returns without
/// writing the terminator, leaving the whole (partly modified) string.
fn decode_pointer_inplace(s: &[u8]) -> Vec<u8> {
    let mut buf = s.to_vec();
    let mut decoded = 0usize; // decoded_string
    let mut i = 0usize; // string
    loop {
        if i >= buf.len() {
            // *string == '\0': decoded_string[0] = '\0'
            buf.truncate(decoded);
            return buf;
        }
        if buf[i] == b'~' {
            let next = buf.get(i + 1).copied(); // the NUL at the end reads as None
            if next == Some(b'0') {
                buf[decoded] = b'~';
            } else if next == Some(b'1') {
                // decoded + 1 <= i + 1 <= len - 1 here (the '1' is a real byte)
                buf[decoded + 1] = b'/';
            } else {
                // invalid escape sequence: return without a terminator
                return buf;
            }
            i += 2; // string++ in the body, plus the loop's string++
        } else {
            i += 1;
        }
        decoded += 1;
    }
}

/// cJSON_Utils.c's compare_json(): unlike cJSON_Compare(), it sorts the members of both
/// objects first (sort_object, in place in C - on the document that is observable in the
/// dump) and then compares the members pairwise in that order, checking the keys as it
/// goes. The patch side's sorting is not observable (the patches are thrown away), so it
/// happens on a sorted copy there.
fn compare_json(a: &mut Json, b: &Json, case_sensitive: bool) -> bool {
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        // mismatched type (this also covers the NULL inputs: they never reach here)
        return false;
    }

    if let (Json::Object(_), Json::Object(_)) = (&*a, b) {
        // objects: sort both member lists (in place in C), then compare pairwise
        sort_object(a, case_sensitive); // in place, as in C
        let mut b_sorted = b.clone();
        sort_object(&mut b_sorted, case_sensitive); // C sorts b in place; not observable
        let Json::Object(am) = a else { unreachable!() };
        let Json::Object(bm) = &b_sorted else { unreachable!() };
        for i in 0..am.len().min(bm.len()) {
            // compare object keys
            if !keys_equal(&am[i].0, &bm[i].0, case_sensitive) {
                // missing member
                return false;
            }
            if !compare_json(&mut am[i].1, &bm[i].1, case_sensitive) {
                return false;
            }
        }
        // object length mismatch (one of both children is not null)
        return am.len() == bm.len();
    }

    match (&mut *a, b) {
        // null, true or false: an equal type is enough
        (Json::Null, _) | (Json::True, _) | (Json::False, _) => true,

        (Json::Number(x), Json::Number(y)) => {
            if valueint(*x) != valueint(*y) || !compare_double(*x, *y) {
                false
            } else {
                true
            }
        }

        (Json::String(x), Json::String(y)) => c_str(x) == c_str(y),

        (Json::Array(xs), Json::Array(ys)) => {
            for (x, y) in xs.iter_mut().zip(ys.iter()) {
                if !compare_json(x, y, case_sensitive) {
                    return false;
                }
            }
            // array size mismatch? (one of both children is not NULL)
            xs.len() == ys.len()
        }

        // the discriminants matched, and objects are handled above
        _ => false,
    }
}

/// detach_path() (cJSON_Utils.c): split the path at the last '/', find the parent,
/// decode the last segment, and detach the item there. None when nothing could be
/// detached (no '/', no parent, bad index, no such member). Note that the C detaches
/// object members case-insensitively even in case-sensitive mode: it calls
/// cJSON_DetachItemFromObject, not the CaseSensitive variant.
fn detach_path(doc: &mut Doc, path: &[u8], case_sensitive: bool) -> Option<Json> {
    let slash = match path.iter().rposition(|&c| c == b'/') {
        Some(slash) => slash,
        None => return None, // strrchr found no '/': cleanup, return NULL
    };
    let parent_pointer = &path[..slash];
    let child_raw = &path[slash + 1..];

    // In C the parent is found before the child is decoded; decoding only touches the
    // child's own buffer, so the order does not matter here.
    let parent = find(doc, parent_pointer, case_sensitive)?;
    let child = decode_pointer_inplace(child_raw);

    match parent {
        Json::Array(items) => {
            // detach_item_from_array: the item must exist
            let index = decode_array_index(&child)?;
            if index < items.len() {
                Some(items.remove(index))
            } else {
                None
            }
        }
        Json::Object(members) => {
            // cJSON_DetachItemFromObject: the first member whose key matches, case-
            // insensitively, whatever the case flag says
            let pos = members.iter().position(|(k, _)| keys_equal(k, &child, false))?;
            Some(members.remove(pos).1)
        }
        // parent is NULL or neither array nor object: cleanup, return NULL
        _ => None,
    }
}

/// apply_patch() (cJSON_Utils.c): one patch against the document. Returns cJSON's status
/// code; on failure the document keeps whatever the patch did before it failed.
fn apply_patch(doc: &mut Doc, patch: &Json, case_sensitive: bool) -> i32 {
    // The "path" must be a string.
    let path: Vec<u8> = match get_object_item(patch, b"path", case_sensitive) {
        Some(Json::String(s)) => c_str(s).to_vec(),
        _ => return 2, // malformed patch
    };

    // The "op" must be a string naming a known operation (the value itself is compared
    // case-sensitively, whatever the flag says).
    let opcode = match get_object_item(patch, b"op", case_sensitive) {
        Some(Json::String(s)) => match c_str(s) {
            b"add" => Op::Add,
            b"remove" => Op::Remove,
            b"replace" => Op::Replace,
            b"move" => Op::Move,
            b"copy" => Op::Copy,
            b"test" => Op::Test,
            _ => return 3,
        },
        _ => return 3,
    };

    if opcode == Op::Test {
        // Compare the value at the path with the patch's "value". compare_json sorts
        // the objects on both sides in place; on the document that is observable.
        let equal = match find(doc, &path, case_sensitive) {
            None => false,
            Some(a) => match get_object_item(patch, b"value", case_sensitive) {
                Some(b) => compare_json(a, b, case_sensitive),
                None => false,
            },
        };
        return if equal { 0 } else { 1 };
    }

    // Special case: the root itself.
    if path.is_empty() {
        match opcode {
            Op::Remove => {
                // overwrite_item with a cJSON_Invalid item: the root is gone
                *doc = Doc::Invalid;
                return 0;
            }
            Op::Replace | Op::Add => {
                let value = match get_object_item(patch, b"value", case_sensitive) {
                    Some(v) => v.clone(),
                    None => return 7, // missing "value" for add/replace
                };
                // overwrite_item copies the value over the root and clears its key;
                // a root parsed from the dump never has one.
                *doc = Doc::Valid(value);
                return 0;
            }
            // move/copy fall through, as in C
            _ => {}
        }
    }

    // remove/replace: get rid of the old item first.
    if opcode == Op::Remove || opcode == Op::Replace {
        if detach_path(doc, &path, case_sensitive).is_none() {
            return 13;
        }
        if opcode == Op::Remove {
            // for remove, this job is done
            return 0;
        }
    }

    // The new value: move/copy take it from "from", add/replace from "value".
    let value: Json = match opcode {
        Op::Move | Op::Copy => {
            let from = match get_object_item(patch, b"from", case_sensitive) {
                None => return 4, // missing "from" for copy/move
                Some(v) => v,
            };
            // A "from" that is not a string has a NULL valuestring in C and points
            // nowhere (in C that would walk a NULL pointer; here it simply finds
            // nothing).
            let from_ptr: Option<&[u8]> = match from {
                Json::String(s) => Some(c_str(s)),
                _ => None,
            };
            let found = match opcode {
                Op::Move => from_ptr.and_then(|p| detach_path(doc, p, case_sensitive)),
                _ => from_ptr.and_then(|p| find_read(doc, p, case_sensitive)).cloned(),
            };
            match found {
                Some(v) => v, // the C duplicates it for copy (only OOM could fail)
                None => return 5,
            }
        }
        _ => match get_object_item(patch, b"value", case_sensitive) {
            Some(v) => v.clone(), // duplicated in C (only OOM could fail)
            None => return 7,
        },
    };

    // Now add "value" to "path": split the pointer into parent and last segment at the
    // last '/'. A path without one has no child at all.
    let (parent_pointer, child) = match path.iter().rposition(|&c| c == b'/') {
        Some(i) => (path[..i].to_vec(), Some(path[i + 1..].to_vec())),
        None => (path.clone(), None),
    };
    let parent = find(doc, &parent_pointer, case_sensitive);
    let child = child.map(|c| decode_pointer_inplace(&c));
    let (parent, child) = match (parent, child) {
        (Some(parent), Some(child)) => (parent, child),
        // couldn't find the object to add to (an empty parent pointer is the root)
        _ => return 9,
    };

    match parent {
        Json::Array(items) => {
            if child.as_slice() == b"-".as_slice() {
                items.push(value); // append
            } else {
                let index = match decode_array_index(&child) {
                    Some(index) => index,
                    None => return 11,
                };
                if index > items.len() {
                    // insert_item_in_array: the item is after the end of the array
                    return 10;
                }
                items.insert(index, value);
            }
        }
        Json::Object(members) => {
            // delete an existing member with the same key (case per the flag), then
            // append the new one at the end
            if let Some(pos) = members.iter().position(|(k, _)| keys_equal(k, &child, case_sensitive)) {
                members.remove(pos);
            }
            members.push((child, value));
        }
        // parent is not an object: couldn't find the object to add to
        _ => return 9,
    }

    0
}

/// cJSONUtils_ApplyPatches / cJSONUtils_ApplyPatchesCaseSensitive: apply every patch in
/// order; the first failing one stops the batch and its status is returned, with the
/// document as the failing patch left it.
pub fn apply_patches(doc: &mut Json, patches: &Json, case_sensitive: bool) -> i32 {
    let Json::Array(items) = patches else {
        return 1; // malformed patches
    };

    let mut state = Doc::Valid(std::mem::replace(doc, Json::Null));
    let mut status = 0;
    for patch in items {
        status = apply_patch(&mut state, patch, case_sensitive);
        if status != 0 {
            break;
        }
    }

    match state {
        Doc::Valid(json) => *doc = json,
        // The root is a cJSON_Invalid item, which the dump format prints as "x" and
        // `Json` cannot represent. No byte-for-byte answer exists for such a case.
        Doc::Invalid => panic!("a patch removed the document root (cJSON_Invalid has no Json representation)"),
    }
    status
}