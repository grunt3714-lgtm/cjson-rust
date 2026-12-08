//! Task: port cJSONUtils_SortObject / cJSONUtils_SortObjectCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The byte at index `i` of a C string: 0 at or past the end (where its NUL is).
fn cbyte(s: &[u8], i: usize) -> u8 {
    if i < s.len() {
        s[i]
    } else {
        0
    }
}

/// The bytes up to the first NUL, the way C sees a string. Keys from the harness never
/// contain a NUL, but C stops at one, so we stop too.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

/// cJSON's `compare_strings` (cJSON_Utils.c): comparison of two keys as C strings.
///
/// * a NULL key on either side compares as 1 ("greater"): array items have no key, so they
///   always compare "greater" than anything, each other included;
/// * case-sensitive: `strcmp` over the bytes up to the first NUL;
/// * case-insensitive: the same, but with `tolower` on each byte, returning the difference
///   of the lowered bytes.
///
/// C's `string1 == string2` pointer shortcut is skipped: distinct nodes never share a key
/// buffer here, and equal contents compare equal anyway.
fn compare_strings(string1: Option<&[u8]>, string2: Option<&[u8]>, case_sensitive: bool) -> i32 {
    let s1 = match string1 {
        Some(s) => c_str(s),
        None => return 1,
    };
    let s2 = match string2 {
        Some(s) => c_str(s),
        None => return 1,
    };

    if case_sensitive {
        // strcmp: byte-wise; the shorter prefix is smaller.
        for i in 0..s1.len().min(s2.len()) {
            if s1[i] != s2[i] {
                return s1[i] as i32 - s2[i] as i32;
            }
        }
        return s1.len() as i32 - s2.len() as i32;
    }

    // `for(; tolower(*string1) == tolower(*string2); s1++, s2++) { if (*string1=='\0') return 0; }
    //  return tolower(*string1) - tolower(*string2);`
    let low = |b: u8| (b as char).to_ascii_lowercase() as u8;
    let mut i = 0usize;
    loop {
        let (a, b) = (cbyte(s1, i), cbyte(s2, i));
        if low(a) != low(b) {
            return low(a) as i32 - low(b) as i32;
        }
        if a == 0 {
            return 0;
        }
        i += 1;
    }
}

/// cJSON's `sort_list` (cJSON_Utils.c): the top-down merge sort of a child list.
///
/// The C walks and relinks nodes in place; the dump only sees the final order, so this works
/// on the list as a sequence, following the C control flow exactly:
/// * fewer than two entries: already sorted, returned as-is;
/// * every consecutive pair compares `< 0` (list already sorted): left unmodified;
/// * otherwise split where the two-pointer walk lands (`len / 2`), sort each half
///   recursively, and merge taking `first` only when `compare_strings < 0` -- on ties the
///   `second` element wins, and a leftover half is appended after the merged part.
fn sort_list<T>(items: Vec<T>, key: fn(&T) -> Option<&[u8]>, case_sensitive: bool) -> Vec<T>
{
    if items.len() < 2 {
        // One entry is sorted already (and so is the empty list).
        return items;
    }

    // Test for list sorted: walk while each key compares `< 0` against its successor.
    let mut i = 0;
    while i + 1 < items.len() && compare_strings(key(&items[i]), key(&items[i + 1]), case_sensitive) < 0 {
        i += 1;
    }
    if i + 1 >= items.len() {
        // Leave sorted lists unmodified.
        return items;
    }

    // The two-pointer walk for the middle: `second` advances once per `current_item`
    // advance of two, so it lands at index `len / 2`.
    let mid = items.len() / 2;
    let mut first: Vec<T> = Vec::with_capacity(mid);
    let mut second: Vec<T> = Vec::with_capacity(items.len() - mid);
    for (idx, item) in items.into_iter().enumerate() {
        if idx < mid {
            first.push(item);
        } else {
            second.push(item);
        }
    }

    // Recursively sort the sub-lists.
    let first = sort_list(first, key, case_sensitive);
    let second = sort_list(second, key, case_sensitive);

    // Merge the sub-lists: take `first` while it compares `< 0` against `second`,
    // otherwise take `second`; then append whichever half is left.
    let mut result = Vec::with_capacity(first.len() + second.len());
    let mut first = first.into_iter().peekable();
    let mut second = second.into_iter().peekable();
    loop {
        match (first.peek(), second.peek()) {
            (Some(a), Some(b)) => {
                if compare_strings(key(a), key(b), case_sensitive) < 0 {
                    result.push(first.next().unwrap());
                } else {
                    result.push(second.next().unwrap());
                }
            }
            (Some(_), None) => {
                // Append rest of first list.
                result.extend(first);
                break;
            }
            (None, Some(_)) => {
                // Append rest of second list.
                result.extend(second);
                break;
            }
            (None, None) => break,
        }
    }
    result
}

/// The key of an object member.
fn member_key(m: &(Vec<u8>, Json)) -> Option<&[u8]> {
    Some(&m.0)
}

/// The key of an array item: cJSON gives array items no key (NULL).
fn item_key(_: &Json) -> Option<&[u8]> {
    None
}

/// cJSON's `sort_object`: `object->child = sort_list(object->child, case_sensitive)`.
///
/// The C does not check the node type: arrays sort their items too (whose NULL keys make
/// every comparison 1, which the merge turns into a full reversal), and scalars have no
/// children and come back untouched.
pub fn sort_object(obj: &mut Json, case_sensitive: bool) {
    match obj {
        Json::Object(members) => {
            let sorted = sort_list(std::mem::take(members), member_key, case_sensitive);
            *members = sorted;
        }
        Json::Array(items) => {
            let sorted = sort_list(std::mem::take(items), item_key, case_sensitive);
            *items = sorted;
        }
        _ => {}
    }
}