//! Task: port parse_number() in cJSON.c.
//! Safe Rust only. Change only this file.

/// `buf` is the whole input followed by one 0 byte (cJSON's buffer, `length` = buf.len()); the number
/// starts at `offset`. Ok((value, offset after the number)) or Err(offset cJSON leaves on failure).
pub fn parse_number(buf: &[u8], offset: usize) -> Result<(f64, usize), usize> {
    // C: copy the run of [0-9+-eE.] (at most sizeof(number_c_string)-1 = 63 bytes) into a
    // temporary buffer, stopping at the first other byte (including the terminating NUL,
    // which is inside the buffer because length counts it).
    let mut i = 0usize;
    while i < 63 {
        let pos = match offset.checked_add(i) {
            Some(p) if p < buf.len() => p,
            _ => break,
        };
        let c = buf[pos];
        if !matches!(c, b'0'..=b'9' | b'+' | b'-' | b'e' | b'E' | b'.') {
            break;
        }
        i += 1;
    }
    let copied = &buf[offset..offset + i]; // offset + i <= buf.len(): the loop never passed buf.len()

    // C: number = strtod(number_c_string, &after_end); if nothing was consumed it failed
    // (after_end == number_c_string) and the input offset is left unchanged.
    //
    // The alphabet is [0-9+-eE.], so strtod can only see C99 decimal-number syntax (no hex,
    // no inf/nan, no whitespace). Consume the longest prefix strtod accepts:
    //   [+-]? ( digits [ '.' digits? ] | '.' digits ) ( [eE] [+-]? digits )?
    // with at least one digit in the mantissa; a trailing 'e'/'E' without digits is not
    // consumed ("1e" parses as "1", "1e+" as "1").
    let n = copied.len();
    let mut j = 0usize;
    if j < n && (copied[j] == b'+' || copied[j] == b'-') {
        j += 1;
    }
    let mut digits = 0usize;
    while j < n && copied[j].is_ascii_digit() {
        j += 1;
        digits += 1;
    }
    if j < n && copied[j] == b'.' {
        j += 1;
        while j < n && copied[j].is_ascii_digit() {
            j += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return Err(offset); // strtod consumed nothing: parse_error, offset unchanged
    }
    if j < n && (copied[j] == b'e' || copied[j] == b'E') {
        let mut k = j + 1;
        if k < n && (copied[k] == b'+' || copied[k] == b'-') {
            k += 1;
        }
        if k < n && copied[k].is_ascii_digit() {
            while k < n && copied[k].is_ascii_digit() {
                k += 1;
            }
            j = k;
        }
    }

    // The prefix is exactly what strtod would parse. Rust's f64 parser is correctly rounded,
    // like strtod, and yields inf/-inf on overflow and the rounded subnormal (or zero) on
    // underflow, matching strtod's answers bit for bit.
    let text = match std::str::from_utf8(&copied[..j]) {
        Ok(t) => t,
        Err(_) => return Err(offset), // unreachable: the prefix is ASCII
    };
    match text.parse::<f64>() {
        Ok(value) => Ok((value, offset + j)), // C: input_buffer->offset += after_end - start
        Err(_) => Err(offset),                // unreachable for a valid prefix
    }
}