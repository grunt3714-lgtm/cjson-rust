//! Task: port cJSON_ParseWithLengthOpts(buf, buf.len(), &end, 1) with parse_value, parse_array, parse_object,
//! skip_utf8_bom and buffer_skip_whitespace in cJSON.c.
//! Safe Rust only. Change only this file.
//!
//! Branch for branch after cJSON 1.7.18. Two things about the error offset are worth spelling out,
//! because they are what the checker compares:
//!   * cJSON never records a separate error position - the failure offset in
//!     cJSON_ParseWithLengthOpts is always `buffer.offset`, clamped to length - 1 - so every parse
//!     step below only moves the offset and returns "no value", exactly like the C `goto fail`;
//!   * on failure cJSON's parse_string() *does* leave its failing offset in buffer.offset, while
//!     parse_number() leaves it untouched, and that difference shows in the reported offset.

use crate::json::Json;
use crate::parse_number::parse_number;
use crate::parse_string::parse_string;

/// cJSON.h: CJSON_NESTING_LIMIT
const NESTING_LIMIT: usize = 1000;

/// cJSON's parse_buffer: content, length (the input plus its terminating 0 byte, so
/// `length == buf.len()`) and offset, plus the nesting depth.
struct Buffer<'a> {
    buf: &'a [u8],
    offset: usize,
    depth: usize,
}

/// can_access_at_index(buffer, index): (offset + index) < length
impl<'a> Buffer<'a> {
    fn can_access(&self, index: usize) -> bool {
        self.offset + index < self.buf.len()
    }

    /// can_read(buffer, size): (offset + size) <= length
    fn can_read(&self, size: usize) -> bool {
        self.offset + size <= self.buf.len()
    }

    /// strncmp(buffer_at_offset(buffer), literal, n): the literals hold no NUL, so a plain
    /// comparison of n bytes is the same test (and can_read already proved they exist).
    fn starts_with(&self, size: usize, literal: &[u8]) -> bool {
        self.can_read(size) && &self.buf[self.offset..self.offset + size] == literal
    }

    /// buffer_skip_whitespace()
    fn skip_whitespace(&mut self) {
        if !self.can_access(0) {
            return;
        }
        while self.can_access(0) && self.buf[self.offset] <= 32 {
            self.offset += 1;
        }
        if self.offset == self.buf.len() {
            self.offset -= 1;
        }
    }

    /// parse_value(): returns None where the C returns false.
    fn parse_value(&mut self) -> Option<Json> {
        /* null */
        if self.starts_with(4, b"null") {
            self.offset += 4;
            return Some(Json::Null);
        }
        /* false */
        if self.starts_with(5, b"false") {
            self.offset += 5;
            return Some(Json::False);
        }
        /* true */
        if self.starts_with(4, b"true") {
            self.offset += 4;
            return Some(Json::True);
        }
        /* string */
        if self.can_access(0) && self.buf[self.offset] == b'"' {
            return match parse_string(self.buf, self.offset) {
                Ok((bytes, offset)) => {
                    self.offset = offset;
                    Some(Json::String(bytes))
                }
                // parse_string leaves the failing offset in buffer.offset
                Err(offset) => {
                    self.offset = offset;
                    None
                }
            };
        }
        /* number */
        if self.can_access(0)
            && (self.buf[self.offset] == b'-' || self.buf[self.offset].is_ascii_digit())
        {
            return match parse_number(self.buf, self.offset) {
                Ok((value, offset)) => {
                    self.offset = offset;
                    Some(Json::Number(value))
                }
                // parse_number leaves buffer.offset alone on failure
                Err(_) => None,
            };
        }
        /* array */
        if self.can_access(0) && self.buf[self.offset] == b'[' {
            return self.parse_array();
        }
        /* object */
        if self.can_access(0) && self.buf[self.offset] == b'{' {
            return self.parse_object();
        }

        None
    }

    /// parse_array()
    fn parse_array(&mut self) -> Option<Json> {
        if self.depth >= NESTING_LIMIT {
            return None; /* to deeply nested */
        }
        self.depth += 1;

        if !self.can_access(0) || self.buf[self.offset] != b'[' {
            return None; /* not an array */
        }

        self.offset += 1;
        self.skip_whitespace();

        let mut items: Vec<Json> = Vec::new();

        if self.can_access(0) && self.buf[self.offset] == b']' {
            /* empty array */
            return self.close_array(items);
        }

        /* check if we skipped to the end of the buffer */
        if !self.can_access(0) {
            self.offset -= 1;
            return None;
        }

        /* step back to character in front of the first element */
        self.offset -= 1;
        /* loop through the comma separated array elements */
        loop {
            /* parse next value */
            self.offset += 1;
            self.skip_whitespace();
            match self.parse_value() {
                Some(value) => items.push(value),
                None => return None, /* failed to parse value */
            }
            self.skip_whitespace();

            if !(self.can_access(0) && self.buf[self.offset] == b',') {
                break;
            }
        }

        if !self.can_access(0) || self.buf[self.offset] != b']' {
            return None; /* expected end of array */
        }

        self.close_array(items)
    }

    /// parse_array()'s `success:` label
    fn close_array(&mut self, items: Vec<Json>) -> Option<Json> {
        self.depth -= 1;
        self.offset += 1;
        Some(Json::Array(items))
    }

    /// parse_object()
    fn parse_object(&mut self) -> Option<Json> {
        if self.depth >= NESTING_LIMIT {
            return None; /* to deeply nested */
        }
        self.depth += 1;

        if !self.can_access(0) || self.buf[self.offset] != b'{' {
            return None; /* not an object */
        }

        self.offset += 1;
        self.skip_whitespace();

        let mut members: Vec<(Vec<u8>, Json)> = Vec::new();

        if self.can_access(0) && self.buf[self.offset] == b'}' {
            /* empty object */
            return self.close_object(members);
        }

        /* check if we skipped to the end of the buffer */
        if !self.can_access(0) {
            self.offset -= 1;
            return None;
        }

        /* step back to character in front of the first element */
        self.offset -= 1;
        /* loop through the comma separated members */
        loop {
            if !self.can_access(1) {
                return None; /* nothing comes after the comma */
            }

            /* parse the name of the child */
            self.offset += 1;
            self.skip_whitespace();
            let (key, offset) = match parse_string(self.buf, self.offset) {
                Ok(parsed) => parsed,
                Err(offset) => {
                    self.offset = offset;
                    return None; /* failed to parse name */
                }
            };
            self.offset = offset;
            self.skip_whitespace();

            // C swaps valuestring into string here; the key is just the parsed name.
            if !self.can_access(0) || self.buf[self.offset] != b':' {
                return None; /* invalid object */
            }

            /* parse the value */
            self.offset += 1;
            self.skip_whitespace();
            let value = match self.parse_value() {
                Some(value) => value,
                None => return None, /* failed to parse value */
            };
            members.push((key, value));
            self.skip_whitespace();

            if !(self.can_access(0) && self.buf[self.offset] == b',') {
                break;
            }
        }

        if !self.can_access(0) || self.buf[self.offset] != b'}' {
            return None; /* expected end of object */
        }

        self.close_object(members)
    }

    /// parse_object()'s `success:` label
    fn close_object(&mut self, members: Vec<(Vec<u8>, Json)>) -> Option<Json> {
        self.depth -= 1;
        self.offset += 1;
        Some(Json::Object(members))
    }
}

/// `buf` is the input followed by one 0 byte, parsed with require_null_terminated = true.
/// Ok(value) or Err(error offset: what cJSON_ParseWithLengthOpts stores in return_parse_end).
/// Use crate::parse_number::parse_number and crate::parse_string::parse_string.
pub fn parse(buf: &[u8]) -> Result<Json, usize> {
    if buf.is_empty() {
        // 0 == buffer_length: cJSON fails before touching the buffer
        return Err(0);
    }

    let mut buffer = Buffer {
        buf,
        offset: 0,
        depth: 0,
    };

    /* skip_utf8_bom(): only at offset 0, and can_access_at_index(buffer, 4) */
    if buffer.offset == 0 && buffer.can_access(4) && buffer.starts_with(3, &[0xEF, 0xBB, 0xBF]) {
        buffer.offset += 3;
    }

    buffer.skip_whitespace();
    let value = buffer.parse_value();

    /* require_null_terminated: skip whitespace, then the next byte must be the terminator */
    match value {
        Some(value) => {
            buffer.skip_whitespace();
            if buffer.offset >= buffer.buf.len() || buffer.buf[buffer.offset] != 0 {
                Err(error_offset(&buffer))
            } else {
                Ok(value)
            }
        }
        None => Err(error_offset(&buffer)),
    }
}

/// cJSON_ParseWithLengthOpts()'s fail: label - the offset it hands back.
fn error_offset(buffer: &Buffer) -> usize {
    if buffer.offset < buffer.buf.len() {
        buffer.offset
    } else if buffer.buf.len() > 0 {
        buffer.buf.len() - 1
    } else {
        0
    }
}