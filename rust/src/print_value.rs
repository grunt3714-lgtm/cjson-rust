//! Task: port cJSON_Print (formatted = true) and cJSON_PrintUnformatted with print_value, print_array and
//! print_object in cJSON.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// Use crate::print_number::print_number and crate::print_string::print_string.
pub fn print(v: &Json, formatted: bool) -> Vec<u8> {
    let _ = (v, formatted);
    todo!("port cJSON_Print")
}
