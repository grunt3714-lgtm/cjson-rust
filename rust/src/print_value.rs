//! Task: port cJSON_Print (formatted = true) and cJSON_PrintUnformatted with print_value, print_array and
//! print_object in cJSON.c.
//! Safe Rust only. Change only this file.

use crate::json::Json;
use crate::print_number::print_number;
use crate::print_string::print_string;

/// Use crate::print_number::print_number and crate::print_string::print_string.
pub fn print(v: &Json, formatted: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // output_buffer->depth, the tab depth print_object/print_array track
    let mut depth: usize = 0;
    print_value(v, formatted, &mut out, &mut depth);
    out
}

/// print_value(): dispatch on the value's type into the output bytes.
fn print_value(v: &Json, formatted: bool, out: &mut Vec<u8>, depth: &mut usize) {
    match v {
        Json::Null => out.extend_from_slice(b"null"),
        Json::False => out.extend_from_slice(b"false"),
        Json::True => out.extend_from_slice(b"true"),
        Json::Number(d) => out.extend_from_slice(&print_number(*d)),
        Json::String(s) => out.extend_from_slice(&print_string(s)),
        Json::Array(items) => print_array(items, formatted, out, depth),
        Json::Object(members) => print_object(members, formatted, out, depth),
    }
}

/// print_array(): '[' then each element, comma (plus a space when formatting) between, then ']'.
/// Like the C original this never breaks lines or indents; it only tracks the depth for nested values.
fn print_array(items: &[Json], formatted: bool, out: &mut Vec<u8>, depth: &mut usize) {
    out.push(b'[');
    *depth += 1;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(b',');
            if formatted {
                out.push(b' ');
            }
        }
        print_value(item, formatted, out, depth);
    }
    out.push(b']');
    *depth -= 1;
}

/// print_object(): '{' (then a newline when formatting), one member per line when formatting -
/// tabs to the depth, the quoted key, ':', a tab, the value, then ',' if not last and a newline -
/// and finally the depth-1 tabs and '}'.
fn print_object(members: &[(Vec<u8>, Json)], formatted: bool, out: &mut Vec<u8>, depth: &mut usize) {
    out.push(b'{');
    *depth += 1;
    if formatted {
        out.push(b'\n');
    }
    for (i, (key, value)) in members.iter().enumerate() {
        if formatted {
            for _ in 0..*depth {
                out.push(b'\t');
            }
        }
        out.extend_from_slice(&print_string(key));
        out.push(b':');
        if formatted {
            out.push(b'\t');
        }
        print_value(value, formatted, out, depth);
        if i + 1 < members.len() {
            out.push(b',');
        }
        if formatted {
            out.push(b'\n');
        }
    }
    if formatted {
        for _ in 0..(*depth - 1) {
            out.push(b'\t');
        }
    }
    out.push(b'}');
    *depth -= 1;
}