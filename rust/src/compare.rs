//! Task: port cJSON_Compare() in cJSON.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// cJSON_Compare(a, b, case_sensitive) != 0.
pub fn compare(a: &Json, b: &Json, case_sensitive: bool) -> bool {
    let _ = (a, b, case_sensitive);
    todo!("port cJSON_Compare")
}
