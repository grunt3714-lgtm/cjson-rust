//! Task: port print_string_ptr() in cJSON.c.
//! Safe Rust only. Change only this file.

/// The quoted, escaped bytes cJSON prints for the C string `s` (no NUL inside).
pub fn print_string(s: &[u8]) -> Vec<u8> {
    // cJSON walks a C string: stop at the first NUL byte.
    let input = match s.iter().position(|&b| b == 0) {
        Some(n) => &s[..n],
        None => s,
    };

    let mut out: Vec<u8> = Vec::with_capacity(input.len() + 2);
    out.push(b'"');

    let mut hex = [0u8; 4];
    for &c in input {
        match c {
            b'"' => {
                out.push(b'\\');
                out.push(b'"');
            }
            b'\\' => {
                out.push(b'\\');
                out.push(b'\\');
            }
            0x08 => {
                out.push(b'\\');
                out.push(b'b');
            }
            0x0c => {
                out.push(b'\\');
                out.push(b'f');
            }
            b'\n' => {
                out.push(b'\\');
                out.push(b'n');
            }
            b'\r' => {
                out.push(b'\\');
                out.push(b'r');
            }
            b'\t' => {
                out.push(b'\\');
                out.push(b't');
            }
            c if c < 32 => {
                // sprintf("%u%04x", c): always "u00xx" for c < 32, lowercase hex.
                out.push(b'\\');
                out.push(b'u');
                out.push(b'0');
                out.push(b'0');
                hex[2] = b"0123456789abcdef"[(c >> 4) as usize];
                hex[3] = b"0123456789abcdef"[(c & 0xf) as usize];
                out.push(hex[2]);
                out.push(hex[3]);
            }
            c => out.push(c),
        }
    }

    out.push(b'"');
    out
}