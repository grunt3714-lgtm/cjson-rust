//! Task: port parse_string() in cJSON.c (with parse_hex4 and utf16_literal_to_utf8).
//! Safe Rust only. Change only this file.
//!
//! The C original is the specification: every branch below mirrors cJSON.c
//! (reference/cJSON.c, parse_hex4 / utf16_literal_to_utf8 / parse_string) so that
//! the decoded bytes, the offset after the closing quote and the offset reported on
//! failure are identical, including the odd corners:
//!   * parse_hex4() returns 0 for anything that is not a hex digit, so "\uZZZZ"
//!     decodes to a single 0 byte and succeeds;
//!   * failures before the main loop report input_pointer, which is still
//!     one past the opening quote (cJSON initialises it before the `\"` test);
//!   * failures inside the escape loop report the offset of the backslash.

/// `buf` is the whole input followed by one 0 byte; the string's opening quote is at `offset`.
/// Ok((decoded bytes, offset after the closing quote)) or Err(the offset cJSON reports).
pub fn parse_string(buf: &[u8], offset: usize) -> Result<(Vec<u8>, usize), usize> {
    // `input_buffer->length` is buf.len(): the input plus its terminating 0 byte.
    let len = buf.len();

    /* not a string */
    match buf.get(offset) {
        Some(&c) if c == b'"' => {}
        // cJSON fails here with input_pointer already set to content + offset + 1.
        _ => return Err(offset.wrapping_add(1)),
    }

    /* calculate the end of the string literal (input_end) and how many bytes the
     * overestimate of the output may skip */
    let mut input_end = offset.wrapping_add(1);
    while input_end < len && buf[input_end] != b'"' {
        /* is escape sequence */
        if buf[input_end] == b'\\' {
            if input_end + 1 >= len {
                /* prevent buffer overflow when last input character is a backslash */
                return Err(offset.wrapping_add(1));
            }
            input_end += 1;
        }
        input_end += 1;
    }
    if input_end >= len || buf[input_end] != b'"' {
        return Err(offset.wrapping_add(1)); /* string ended unexpectedly */
    }

    /* the closing quote; input_pointer is one past the opening quote */
    let mut ip = offset.wrapping_add(1);
    let mut out: Vec<u8> = Vec::new();

    /* loop through the string literal */
    while ip < input_end {
        if buf[ip] != b'\\' {
            out.push(buf[ip]);
            ip += 1;
            continue;
        }
        /* escape sequence */
        let sequence_length;
        // ip + 1 <= input_end - 1 < len, so this byte exists (cJSON's own bounds check
        // `(input_end - input_pointer) < 1` can never fire while ip < input_end).
        match buf[ip + 1] {
            b'b' => {
                out.push(0x08);
                sequence_length = 2;
            }
            b'f' => {
                out.push(0x0C);
                sequence_length = 2;
            }
            b'n' => {
                out.push(b'\n');
                sequence_length = 2;
            }
            b'r' => {
                out.push(b'\r');
                sequence_length = 2;
            }
            b't' => {
                out.push(b'\t');
                sequence_length = 2;
            }
            b'"' | b'\\' | b'/' => {
                out.push(buf[ip + 1]);
                sequence_length = 2;
            }
            /* UTF-16 literal */
            b'u' => {
                let n = utf16_literal_to_utf8(&buf[ip..input_end], &mut out);
                if n == 0 {
                    /* failed to convert UTF16-literal to UTF-8 */
                    return Err(ip);
                }
                sequence_length = n as usize;
            }
            _ => return Err(ip),
        }
        ip += sequence_length;
    }

    Ok((out, input_end + 1))
}

/// Parse 4 hex digits. cJSON returns 0 for the first non-hex digit it sees
/// (including the terminating 0 byte), and keeps whatever it has accumulated.
fn parse_hex4(input: &[u8]) -> u32 {
    let mut h: u32 = 0;
    for i in 0..4usize {
        let c = match input.get(i) {
            Some(&c) => c,
            None => return 0,
        };
        if c.is_ascii_digit() {
            h += (c - b'0') as u32;
        } else if (b'A'..=b'F').contains(&c) {
            h += 10 + (c - b'A') as u32;
        } else if (b'a'..=b'f').contains(&c) {
            h += 10 + (c - b'a') as u32;
        } else {
            /* invalid */
            return 0;
        }
        if i < 3 {
            /* shift left to make place for the next nibble */
            h = h << 4;
        }
    }
    h
}

/// Convert one or two `\uXXXX` sequences to UTF-8, appending to `out`.
/// `input` starts at the backslash and ends at the closing quote; the return value
/// is the number of input bytes consumed, or 0 when cJSON would fail.
fn utf16_literal_to_utf8(input: &[u8], out: &mut Vec<u8>) -> u32 {
    let mut codepoint: u64 = 0;
    let sequence_length: u32;

    if input.len() < 6 {
        /* input ends unexpectedly */
        return 0;
    }

    /* get the first utf16 sequence */
    let first_code = parse_hex4(&input[2..]);

    /* check that the code is valid */
    if (0xDC00..=0xDFFF).contains(&first_code) {
        return 0;
    }

    if (0xD800..=0xDBFF).contains(&first_code) {
        /* UTF16 surrogate pair */
        let second = &input[6..];
        if second.len() < 6 {
            /* input ends unexpectedly */
            return 0;
        }
        if second[0] != b'\\' || second[1] != b'u' {
            /* missing second half of the surrogate pair */
            return 0;
        }
        let second_code = parse_hex4(&second[2..]);
        if second_code < 0xDC00 || second_code > 0xDFFF {
            /* invalid second half of the surrogate pair */
            return 0;
        }
        /* calculate the unicode codepoint from the surrogate pair */
        codepoint = 0x10000
            + (((first_code & 0x3FF) << 10) | (second_code & 0x3FF)) as u64;
        sequence_length = 12; /* \uXXXX\uXXXX */
    } else {
        sequence_length = 6; /* \uXXXX */
        codepoint = first_code as u64;
    }

    /* encode as UTF-8: 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx at most */
    let utf8_length: u32;
    let first_byte_mark: u64;
    if codepoint < 0x80 {
        utf8_length = 1;
        first_byte_mark = 0x00;
    } else if codepoint < 0x800 {
        utf8_length = 2;
        first_byte_mark = 0xC0; /* 11000000 */
    } else if codepoint < 0x10000 {
        utf8_length = 3;
        first_byte_mark = 0xE0; /* 11100000 */
    } else if codepoint <= 0x10FFFF {
        utf8_length = 4;
        first_byte_mark = 0xF0; /* 11110000 */
    } else {
        /* invalid unicode codepoint */
        return 0;
    }

    /* encode as utf8: the C code fills the trailing bytes from the last one
     * backwards, then writes the first byte, so the bytes go into fixed slots */
    let start = out.len();
    out.resize(start + utf8_length as usize, 0);
    let mut cp = codepoint;
    let mut position = utf8_length;
    while position > 1 {
        /* 10xxxxxx */
        out[start + (position - 1) as usize] = ((cp | 0x80) & 0xBF) as u8;
        cp >>= 6;
        position -= 1;
    }
    /* encode first byte */
    if utf8_length > 1 {
        out[start] = ((cp | first_byte_mark) & 0xFF) as u8;
    } else {
        out[start] = (cp & 0x7F) as u8;
    }

    sequence_length
}