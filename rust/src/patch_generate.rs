//! Task: port cJSONUtils_GeneratePatches / cJSONUtils_GeneratePatchesCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The patch array cJSON generates from `from` to `to`. cJSON sorts objects of both while it works;
/// do the same if your output depends on it.
pub fn generate_patches(from: &mut Json, to: &mut Json, case_sensitive: bool) -> Json {
    let _ = (from, to, case_sensitive);
    todo!("port cJSONUtils_GeneratePatches")
}
