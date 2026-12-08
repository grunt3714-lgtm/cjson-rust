//! Task: port cJSONUtils_MergePatch / cJSONUtils_MergePatchCaseSensitive in cJSON_Utils.c (RFC 7386).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The result of merging `patch` into `target` (cJSON consumes target and returns the result).
pub fn merge_patch(target: Json, patch: &Json, case_sensitive: bool) -> Json {
    let _ = (target, patch, case_sensitive);
    todo!("port cJSONUtils_MergePatch")
}
