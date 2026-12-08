//! Task: port cJSON_ParseWithLengthOpts(buf, buf.len(), &end, 1) with parse_value, parse_array, parse_object,
//! skip_utf8_bom and buffer_skip_whitespace in cJSON.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;

/// `buf` is the input followed by one 0 byte, parsed with require_null_terminated = true.
/// Ok(value) or Err(error offset: what cJSON_ParseWithLengthOpts stores in return_parse_end).
/// Use crate::parse_number::parse_number and crate::parse_string::parse_string.
pub fn parse(buf: &[u8]) -> Result<Json, usize> {
    let _ = (buf);
    todo!("port cJSON_ParseWithLengthOpts")
}
