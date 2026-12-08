//! Task: port cJSON_GetObjectItem / cJSON_GetObjectItemCaseSensitive (get_object_item, case_insensitive_strcmp).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The member cJSON returns for `key` (no NUL inside), or None.
pub fn get_object_item<'a>(obj: &'a Json, key: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    // In C, get_object_item walks object->child regardless of the object's type,
    // but only members of an object carry a `string` (key); every other child has
    // a NULL `string` and is skipped by both branches (the case-sensitive loop
    // requires `string != NULL`, and case_insensitive_strcmp returns 1 for a
    // NULL string2). In the Rust representation only Json::Object members carry
    // keys, so any other variant has no matchable child.
    let Json::Object(members) = obj else {
        return None;
    };
    for (k, v) in members {
        let hit = if case_sensitive {
            k == key
        } else {
            ci_eq(key, k)
        };
        if hit {
            return Some(v);
        }
    }
    None
}

/// Case-insensitive equality of two byte strings, matching C's
/// case_insensitive_strcmp over NUL-terminated strings. Neither side contains a
/// NUL here, and `to_ascii_lowercase` on a `u8` matches C's `tolower` (C locale)
/// for every byte value.
fn ci_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}