//! Task: port cJSONUtils_GetPointer / cJSONUtils_GetPointerCaseSensitive in cJSON_Utils.c (RFC 6901).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The value the JSON Pointer `pointer` (no NUL inside) points to, or None.
pub fn get_pointer<'a>(v: &'a Json, pointer: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    let _ = (v, pointer, case_sensitive);
    todo!("port cJSONUtils_GetPointer")
}
