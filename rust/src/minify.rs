//! Task: port cJSON_Minify() in cJSON.c (with skip_oneline_comment, skip_multiline_comment, minify_string).
//! Safe Rust only. Change only this file.

/// `text` is a C string (no NUL inside); return what cJSON_Minify leaves in the buffer.
pub fn minify(text: &[u8]) -> Vec<u8> {
    let _ = (text);
    todo!("port cJSON_Minify")
}
