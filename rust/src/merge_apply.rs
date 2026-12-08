//! Task: port cJSONUtils_MergePatch / cJSONUtils_MergePatchCaseSensitive in cJSON_Utils.c (RFC 7386).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// RFC 7386 merge patch, matching `merge_patch()` in cJSON_Utils.c exactly.
///
/// `target` is consumed (cJSON deletes it); `patch` is only read. The C original detaches the
/// existing member for a key before recursing and then appends the result, so a merged key moves
/// to the end of the object and takes the patch's key spelling. Key lookup takes the *first*
/// matching member (duplicate keys are allowed), compared with `strcmp` or, when not
/// case-sensitive, cJSON's `case_insensitive_strcmp` (ASCII `tolower`, so only A-Z fold).
fn merge(target: Option<Json>, patch: &Json, case_sensitive: bool) -> Json {
    // A non-object patch (scalar, array or null) replaces the target wholesale: duplicate it.
    let patch_members = match patch {
        Json::Object(members) => members,
        _ => return patch.clone(),
    };

    // A target that is not an object (missing, or a scalar/array) is replaced by an empty object.
    let mut members: Vec<(Vec<u8>, Json)> = match target {
        Some(Json::Object(members)) => members,
        _ => Vec::new(),
    };

    for (key, value) in patch_members.iter() {
        if let Json::Null = value {
            // RFC 7386: an explicit null removes the key from the target.
            remove_first(&mut members, key, case_sensitive);
        } else {
            // Detach the current value for this key (if any), merge into it, then append.
            let replace_me = detach_first(&mut members, key, case_sensitive);
            let replacement = merge(replace_me, value, case_sensitive);
            members.push((key.clone(), replacement));
        }
    }

    Json::Object(members)
}

/// cJSON's `case_insensitive_strcmp(...) == 0`: equal length and equal under ASCII case folding.
fn key_eq(a: &[u8], b: &[u8], case_sensitive: bool) -> bool {
    if case_sensitive {
        a == b
    } else {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
    }
}

/// Index of the first member whose key matches, as `cJSON_GetObjectItem` finds it.
fn find_first(members: &[(Vec<u8>, Json)], key: &[u8], case_sensitive: bool) -> Option<usize> {
    members.iter().position(|(k, _)| key_eq(k, key, case_sensitive))
}

/// `cJSON_DetachItemFromObject[CaseSensitive]`: unlink the first match and hand back its value.
fn detach_first(members: &mut Vec<(Vec<u8>, Json)>, key: &[u8], case_sensitive: bool) -> Option<Json> {
    let idx = find_first(members, key, case_sensitive)?;
    Some(members.remove(idx).1)
}

/// `cJSON_DeleteItemFromObject[CaseSensitive]`: unlink and drop the first match.
fn remove_first(members: &mut Vec<(Vec<u8>, Json)>, key: &[u8], case_sensitive: bool) {
    if let Some(idx) = find_first(members, key, case_sensitive) {
        members.remove(idx);
    }
}

/// The result of merging `patch` into `target` (cJSON consumes target and returns the result).
pub fn merge_patch(target: Json, patch: &Json, case_sensitive: bool) -> Json {
    merge(Some(target), patch, case_sensitive)
}