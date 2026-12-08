//! Task: port cJSON_GetObjectItem / cJSON_GetObjectItemCaseSensitive (get_object_item, case_insensitive_strcmp).
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// The member cJSON returns for `key` (no NUL inside), or None.
pub fn get_object_item<'a>(obj: &'a Json, key: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    let _ = (obj, key, case_sensitive);
    todo!("port cJSON_GetObjectItem")
}
