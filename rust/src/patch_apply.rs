//! Task: port cJSONUtils_ApplyPatches / cJSONUtils_ApplyPatchesCaseSensitive in cJSON_Utils.c (RFC 6902).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// Apply `patches` to `doc` in place, exactly as cJSON does (including what is left in `doc` when a
/// patch fails); return cJSON's status code (0 = success).
pub fn apply_patches(doc: &mut Json, patches: &Json, case_sensitive: bool) -> i32 {
    let _ = (doc, patches, case_sensitive);
    todo!("port cJSONUtils_ApplyPatches")
}
