//! Task: port cJSONUtils_SortObject / cJSONUtils_SortObjectCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// Sort `obj` in place exactly as cJSON does.
pub fn sort_object(obj: &mut Json, case_sensitive: bool) {
    let _ = (obj, case_sensitive);
    todo!("port cJSONUtils_SortObject")
}
