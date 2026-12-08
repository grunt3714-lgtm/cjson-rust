//! Task: port parse_number() in cJSON.c.
//! Safe Rust only. Change only this file.

/// `buf` is the whole input followed by one 0 byte (cJSON's buffer, `length` = buf.len()); the number
/// starts at `offset`. Ok((value, offset after the number)) or Err(offset cJSON leaves on failure).
pub fn parse_number(buf: &[u8], offset: usize) -> Result<(f64, usize), usize> {
    let _ = (buf, offset);
    todo!("port parse_number")
}
