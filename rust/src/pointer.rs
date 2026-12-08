//! Task: port cJSONUtils_GetPointer / cJSONUtils_GetPointerCaseSensitive in cJSON_Utils.c (RFC 6901).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// C strings end at the first NUL byte.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

/// decode_array_index_from_pointer(): parse an array index from the pointer.
/// Mirrors the C original, including its loop condition `pointer[0] <= '9'`
/// (a bug: once the first char is a digit, every byte >= '0' is consumed) and
/// the size_t wrap-around of the accumulation.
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

/// compare_pointers(): compare one path token of `name` (an object key) with
/// `pointer`, honouring the ~0 (~) and ~1 (/) escapes and the case flag.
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

/// The value the JSON Pointer `pointer` (no NUL inside) points to, or None.
pub fn get_pointer<'a>(v: &'a Json, pointer: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    let pointer = c_str(pointer);
    let mut current = v;
    let mut i = 0;

    // follow the path of the pointer
    while i < pointer.len() && pointer[i] == b'/' {
        i += 1;
        match current {
            Json::Array(items) => {
                let index = decode_array_index(&pointer[i..])?;
                current = items.get(index)?;
            }
            Json::Object(members) => {
                // GetObjectItem: first member whose key matches the token.
                let found = members
                    .iter()
                    .find(|(k, _)| compare_pointers(k, &pointer[i..], case_sensitive))
                    .map(|(_, val)| val);
                current = found?;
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