//! The value type every task works with, and the dump format the checker uses to move values between the C reference
//! and this crate. PROTECTED: tasks never change this file.
//!
//! Strings and keys are bytes, not `String`: cJSON passes bytes through untouched (invalid UTF-8 included), and so
//! must the port. Objects keep their members in order and allow duplicate keys, as cJSON does.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    False,
    True,
    Number(f64),
    String(Vec<u8>),
    Array(Vec<Json>),
    Object(Vec<(Vec<u8>, Json)>),
}

/// cJSON's `valueint` for a number: the double, saturated to i32 (cJSON_SetNumberHelper / parse_number).
pub fn valueint(d: f64) -> i32 {
    if d >= i32::MAX as f64 {
        i32::MAX
    } else if d <= i32::MIN as f64 {
        i32::MIN
    } else {
        d as i32
    }
}

// ------------------------------------------------------------------ dump format (see DUMP.md)

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn unhex(s: &[u8]) -> Vec<u8> {
    let v = |c: u8| if c <= b'9' { c - b'0' } else { (c | 32) - b'a' + 10 };
    s.chunks(2).filter(|c| c.len() == 2).map(|c| v(c[0]) * 16 + v(c[1])).collect()
}

/// C strings end at the first NUL byte: the reference harness can only see that far, so neither can we.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

pub fn dump(v: &Json, out: &mut String) {
    match v {
        Json::Null => out.push('n'),
        Json::True => out.push('t'),
        Json::False => out.push('f'),
        Json::Number(d) => out.push_str(&format!("d{:016x}", d.to_bits())),
        Json::String(s) => {
            out.push('s');
            out.push_str(&hex(c_str(s)));
            out.push('.');
        }
        Json::Array(items) => {
            out.push_str(&format!("a{}.", items.len()));
            for i in items {
                dump(i, out);
            }
        }
        Json::Object(members) => {
            out.push_str(&format!("o{}.", members.len()));
            for (k, i) in members {
                out.push('k');
                out.push_str(&hex(c_str(k)));
                out.push('.');
                dump(i, out);
            }
        }
    }
}

pub fn dumps(v: &Json) -> String {
    let mut s = String::new();
    dump(v, &mut s);
    s
}

pub fn undump(s: &[u8], pos: &mut usize) -> Json {
    let c = s[*pos];
    *pos += 1;
    let until_dot = |pos: &mut usize| {
        let start = *pos;
        while s[*pos] != b'.' {
            *pos += 1;
        }
        let r = unhex(&s[start..*pos]);
        *pos += 1;
        r
    };
    match c {
        b'n' => Json::Null,
        b't' => Json::True,
        b'f' => Json::False,
        b'd' => {
            let bits = u64::from_str_radix(std::str::from_utf8(&s[*pos..*pos + 16]).unwrap(), 16).unwrap();
            *pos += 16;
            Json::Number(f64::from_bits(bits))
        }
        b's' => Json::String(until_dot(pos)),
        b'a' | b'o' => {
            let start = *pos;
            while s[*pos] != b'.' {
                *pos += 1;
            }
            let n: usize = std::str::from_utf8(&s[start..*pos]).unwrap().parse().unwrap();
            *pos += 1;
            if c == b'a' {
                Json::Array((0..n).map(|_| undump(s, pos)).collect())
            } else {
                Json::Object(
                    (0..n)
                        .map(|_| {
                            *pos += 1; // 'k'
                            let k = until_dot(pos);
                            (k, undump(s, pos))
                        })
                        .collect(),
                )
            }
        }
        other => panic!("bad dump byte {:?}", other as char),
    }
}

pub fn undumps(s: &[u8]) -> Json {
    let mut p = 0;
    undump(s, &mut p)
}
