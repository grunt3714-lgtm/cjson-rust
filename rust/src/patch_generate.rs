//! Task: port cJSONUtils_GeneratePatches / cJSONUtils_GeneratePatchesCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::{valueint, Json};
use crate::sort::sort_object;

/// The byte at index `i` of a C string: 0 at or past the end (where its NUL is).
fn cbyte(s: &[u8], i: usize) -> u8 {
    if i < s.len() {
        s[i]
    } else {
        0
    }
}

/// The bytes up to the first NUL, the way C sees a string.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

/// C's `strcmp` over the bytes up to the first NUL: the first differing byte decides,
/// and equal strings (both at their NUL) compare 0.
fn strcmp(a: &[u8], b: &[u8]) -> i32 {
    let (a, b) = (c_str(a), c_str(b));
    let mut i = 0usize;
    loop {
        let (x, y) = (cbyte(a, i), cbyte(b, i));
        if x != y {
            return x as i32 - y as i32;
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
}

/// cJSON's `compare_strings` (cJSON_Utils.c) for two keys that both exist (the harness
/// always gives object members a key, so C never sees the NULL-pointer case here):
/// case-sensitive, `strcmp` over the bytes; case-insensitive, the same but with
/// `tolower` on each byte, returning the difference of the lowered bytes.
fn compare_strings(a: &[u8], b: &[u8], case_sensitive: bool) -> i32 {
    if case_sensitive {
        return strcmp(a, b);
    }
    let low = |c: u8| (c as char).to_ascii_lowercase() as u8;
    let mut i = 0usize;
    loop {
        let (x, y) = (cbyte(a, i), cbyte(b, i));
        if low(x) != low(y) {
            return low(x) as i32 - low(y) as i32;
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
}

/// cJSON's `compare_double` (cJSON_Utils.c): a secure comparison, `|a - b| <= max(|a|, |b|) * DBL_EPSILON`.
/// Written exactly as the C ternary so NaN inputs pick the same operand (any NaN pair
/// compares unequal: the difference is NaN and every comparison with it is false).
fn compare_double(a: f64, b: f64) -> bool {
    let max_val = if a.abs() > b.abs() { a.abs() } else { b.abs() };
    (a - b).abs() <= max_val * f64::EPSILON
}

/// cJSON's `encode_string_as_pointer` (cJSON_Utils.c): copy a C string, escaping
/// `/` as `~1` and `~` as `~0`.
fn encode_pointer(out: &mut Vec<u8>, source: &[u8]) {
    for &c in c_str(source) {
        match c {
            b'/' => {
                out.push(b'~');
                out.push(b'1');
            }
            b'~' => {
                out.push(b'~');
                out.push(b'0');
            }
            _ => out.push(c),
        }
    }
}

/// cJSON's `compose_patch` (cJSON_Utils.c): append one patch object to the array:
/// `{"op": operation, "path": path[/pointer-encoded suffix], "value": duplicate(value)?}`.
/// The members go in that order, as the C `cJSON_AddItemToObject` calls create them.
fn compose_patch(patches: &mut Vec<Json>, operation: &[u8], path: &[u8], suffix: Option<&[u8]>, value: Option<&Json>) {
    let full_path = match suffix {
        // sprintf("%s/", path) then encode the suffix behind it: path itself when there is no suffix.
        None => path.to_vec(),
        Some(suffix) => {
            let mut full = Vec::with_capacity(path.len() + 1);
            full.extend_from_slice(path);
            full.push(b'/');
            encode_pointer(&mut full, suffix);
            full
        }
    };
    let mut patch = Vec::with_capacity(3);
    patch.push((b"op".to_vec(), Json::String(operation.to_vec())));
    patch.push((b"path".to_vec(), Json::String(full_path)));
    if let Some(v) = value {
        // cJSON_Duplicate(value, 1): a deep copy; a clone is the same tree.
        patch.push((b"value".to_vec(), v.clone()));
    }
    patches.push(Json::Object(patch));
}

/// The cJSON type tag (the low byte of `type`), for the type comparison in `create_patches`.
#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    False,
    True,
    Null,
    Number,
    String,
    Array,
    Object,
}

fn kind(v: &Json) -> Kind {
    match v {
        Json::False => Kind::False,
        Json::True => Kind::True,
        Json::Null => Kind::Null,
        Json::Number(_) => Kind::Number,
        Json::String(_) => Kind::String,
        Json::Array(_) => Kind::Array,
        Json::Object(_) => Kind::Object,
    }
}

/// cJSON's `create_patches` (cJSON_Utils.c): walk `from` and `to` together, appending the
/// patches that turn `from` into `to` to `patches`. `path` is the pointer of the current
/// node, starting empty. The C frees a path buffer per level; the recursion here clones
/// it the same way, which the output cannot see.
fn create_patches(patches: &mut Vec<Json>, path: &mut Vec<u8>, from: &mut Json, to: &mut Json, case_sensitive: bool) {
    let kf = kind(from);
    if kind(to) != kf {
        // Different kinds: replace the whole node.
        compose_patch(patches, b"replace", path, None, Some(to));
        return;
    }
    match kf {
        // Booleans and nulls carry no value: a pair of them never produces a patch.
        Kind::False | Kind::True | Kind::Null => {}
        Kind::Number => {
            if let (Json::Number(a), Json::Number(b)) = (&mut *from, &mut *to) {
                // valueint saturates to i32 in cJSON_CreateNumber, then the secure double comparison.
                if valueint(*a) != valueint(*b) || !compare_double(*a, *b) {
                    compose_patch(patches, b"replace", path, None, Some(to));
                }
            }
        }
        Kind::String => {
            if let (Json::String(a), Json::String(b)) = (&mut *from, &mut *to) {
                if strcmp(a, b) != 0 {
                    compose_patch(patches, b"replace", path, None, Some(to));
                }
            }
        }
        Kind::Array => {
            if let (Json::Array(from_items), Json::Array(to_items)) = (from, to) {
                // Patches for all elements that exist in both, at path "/<index>".
                // (The C's `index > ULONG_MAX` guard cannot trigger here.)
                let common = from_items.len().min(to_items.len());
                for i in 0..common {
                    let mut new_path = Vec::with_capacity(path.len() + 20);
                    new_path.extend_from_slice(path);
                    new_path.push(b'/');
                    new_path.extend_from_slice(i.to_string().as_bytes());
                    create_patches(patches, &mut new_path, &mut from_items[i], &mut to_items[i], case_sensitive);
                }
                // Remove leftover elements from `from`: the C passes the bare index as the
                // suffix, and compose_patch puts the path back in front of it. Note the C
                // remove loop does NOT increment `index`: every leftover gets the same suffix.
                let remove_at = common.to_string();
                for _ in common..from_items.len() {
                    compose_patch(patches, b"remove", path, Some(remove_at.as_bytes()), None);
                }
                // Add new elements of `to` that were not in `from`.
                for to_child in &to_items[common..] {
                    compose_patch(patches, b"add", path, Some(b"-"), Some(to_child));
                }
            }
        }
        Kind::Object => {
            // Sort both objects in place first, then walk the sorted members together.
            sort_object(from, case_sensitive);
            sort_object(to, case_sensitive);
            if let (Json::Object(from_members), Json::Object(to_members)) = (from, to) {
                let (mut i, mut j) = (0usize, 0usize);
                while i < from_members.len() || j < to_members.len() {
                    let diff = if i >= from_members.len() {
                        1
                    } else if j >= to_members.len() {
                        -1
                    } else {
                        compare_strings(&from_members[i].0, &to_members[j].0, case_sensitive)
                    };
                    if diff == 0 {
                        // Same key on both sides: recurse under path "/<pointer-encoded key>".
                        // The C uses the `from` key for the path even when the case differs.
                        let mut new_path = Vec::with_capacity(path.len() + 1);
                        new_path.extend_from_slice(path);
                        new_path.push(b'/');
                        encode_pointer(&mut new_path, &from_members[i].0);
                        let from_child = &mut from_members[i].1;
                        let to_child = &mut to_members[j].1;
                        create_patches(patches, &mut new_path, from_child, to_child, case_sensitive);
                        i += 1;
                        j += 1;
                    } else if diff < 0 {
                        // Key only in `from`: remove it.
                        compose_patch(patches, b"remove", path, Some(&from_members[i].0), None);
                        i += 1;
                    } else {
                        // Key only in `to`: add it.
                        compose_patch(patches, b"add", path, Some(&to_members[j].0), Some(&to_members[j].1));
                        j += 1;
                    }
                }
            }
        }
    }
}

/// The patch array cJSON generates from `from` to `to`. cJSON sorts objects of both while it works;
/// do the same if your output depends on it.
pub fn generate_patches(from: &mut Json, to: &mut Json, case_sensitive: bool) -> Json {
    // C returns NULL when `from` or `to` is NULL; the harness always passes two values.
    let mut patches: Vec<Json> = Vec::new();
    let mut path: Vec<u8> = Vec::new();
    create_patches(&mut patches, &mut path, from, to, case_sensitive);
    Json::Array(patches)
}