//! Task: port parse_string() in cJSON.c (with parse_hex4 and utf16_literal_to_utf8).
//! Safe Rust only. Change only this file.

/// `buf` is the whole input followed by one 0 byte; the string's opening quote is at `offset`.
/// Ok((decoded bytes, offset after the closing quote)) or Err(the offset cJSON reports).
pub fn parse_string(buf: &[u8], offset: usize) -> Result<(Vec<u8>, usize), usize> {
    let _ = (buf, offset);
    todo!("port parse_string")
}
