//! Task: port cJSON_Minify() in cJSON.c (with skip_oneline_comment, skip_multiline_comment, minify_string).
//! Safe Rust only. Change only this file.

/// `text` is a C string (no NUL inside); return what cJSON_Minify leaves in the buffer.
pub fn minify(text: &[u8]) -> Vec<u8> {
    // cJSON walks a C string: stop at the first NUL byte.
    let s = match text.iter().position(|&b| b == 0) {
        Some(n) => &text[..n],
        None => text,
    };

    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut i = 0;

    while i < s.len() {
        match s[i] {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
            }
            b'/' => {
                if i + 1 < s.len() && s[i + 1] == b'/' {
                    // skip_oneline_comment: drop to and including the newline.
                    i += 2;
                    while i < s.len() && s[i] != b'\n' {
                        i += 1;
                    }
                    if i < s.len() {
                        i += 1;
                    }
                } else if i + 1 < s.len() && s[i + 1] == b'*' {
                    // skip_multiline_comment: drop to and including "*/".
                    i += 2;
                    while i < s.len() {
                        if s[i] == b'*' && i + 1 < s.len() && s[i + 1] == b'/' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                } else {
                    // cJSON 1.7.18 quirk: a lone '/' is dropped, not copied
                    // (the else branch does json++ without writing to into).
                    i += 1;
                }
            }
            b'"' => {
                // minify_string: copy the string verbatim, closing quote included.
                out.push(b'"');
                i += 1;
                while i < s.len() {
                    out.push(s[i]);
                    if s[i] == b'"' {
                        i += 1;
                        break;
                    } else if s[i] == b'\\' && i + 1 < s.len() && s[i + 1] == b'"' {
                        // C: output[1] = '"', input += 1, then the loop's ++ copies
                        // the quote once more; net effect `\"` stays two bytes.
                        out.push(b'"');
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }

    out
}