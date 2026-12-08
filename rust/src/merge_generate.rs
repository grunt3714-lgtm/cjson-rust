//! Task: port cJSONUtils_GenerateMergePatch / cJSONUtils_GenerateMergePatchCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The merge patch cJSON generates from `from` to `to`, or None where it returns NULL.
pub fn generate_merge_patch(from: &mut Json, to: &mut Json, case_sensitive: bool) -> Option<Json> {
    let _ = (from, to, case_sensitive);
    todo!("port cJSONUtils_GenerateMergePatch")
}
