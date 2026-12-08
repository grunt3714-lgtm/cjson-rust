//! Task: port cJSON_Compare() in cJSON.c.
//! Safe Rust only. Change only this file.
//!
//! Branch for branch after cJSON 1.7.18's cJSON_Compare(), with its helpers
//! compare_double() and get_object_item()/case_insensitive_strcmp():
//! numbers within DBL_EPSILON of the larger magnitude, strings compared as C
//! strings (bytes up to the first NUL), arrays pairwise plus a length check, and
//! objects compared twice - once for every member of a against the *first* member
//! of b with a matching key, then the other way round - so a subset is never equal.

use crate::json::Json;

/// DBL_EPSILON, exactly: 2^-52.
const DBL_EPSILON: f64 = f64::from_bits(0x3cb0_0000_0000_0000);

/// cJSON's compare_double(): |a - b| <= max(|a|, |b|) * DBL_EPSILON.
/// False for NaN and for +/-infinity, exactly as the C expression is.
fn compare_double(a: f64, b: f64) -> bool {
    let fabs_a = if a < 0.0 { -a } else { a };
    let fabs_b = if b < 0.0 { -b } else { b };
    let max_val = if fabs_a > fabs_b { fabs_a } else { fabs_b };
    let diff = a - b;
    let diff = if diff < 0.0 { -diff } else { diff };
    diff <= max_val * DBL_EPSILON
}

/// A C string ends at its first NUL byte, and every comparison here (strcmp,
/// case_insensitive_strcmp) stops there too.
fn c_str(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&c| c == 0) {
        Some(i) => &bytes[..i],
        None => bytes,
    }
}

/// cJSON's tolower() in the C locale: A-Z only, every other byte is itself.
fn lower(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// case_insensitive_strcmp(a, b) == 0: same length up to the NUL and equal
/// case-folded bytes.
fn keys_equal(a: &[u8], b: &[u8], case_sensitive: bool) -> bool {
    let (a, b) = (c_str(a), c_str(b));
    if case_sensitive {
        a == b
    } else {
        a.len() == b.len() && a.iter().zip(b.iter()).all(|(&x, &y)| lower(x) == lower(y))
    }
}

/// get_object_item(): the first member of `object` whose key matches `name`, or
/// None. Only objects have children, so anything else finds nothing.
fn get_object_item<'a>(object: &'a Json, name: &[u8], case_sensitive: bool) -> Option<&'a Json> {
    match object {
        Json::Object(members) => members
            .iter()
            .find(|(key, _)| keys_equal(name, key, case_sensitive))
            .map(|(_, value)| value),
        _ => None,
    }
}

/// cJSON_Compare(a, b, case_sensitive) != 0.
pub fn compare(a: &Json, b: &Json, case_sensitive: bool) -> bool {
    // Equal types first (the discriminant is cJSON's `type & 0xFF`; every Json
    // variant is a type cJSON accepts, so its validity switch always passes).
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        return false;
    }
    // "identical objects are equal". The checker hands us two separately parsed
    // values, but the C also answers true for a value compared with itself even
    // when it is a NaN, which no number comparison can do.
    if std::ptr::eq(a, b) {
        return true;
    }

    match (a, b) {
        /* in these cases an equal type is enough */
        (Json::Null, _) | (Json::True, _) | (Json::False, _) => true,

        (Json::Number(x), Json::Number(y)) => compare_double(*x, *y),

        (Json::String(x), Json::String(y)) => {
            let (x, y) = (c_str(x), c_str(y));
            x == y
        }

        (Json::Array(xs), Json::Array(ys)) => {
            // walk both while both have an element ...
            for (x, y) in xs.iter().zip(ys.iter()) {
                if !compare(x, y, case_sensitive) {
                    return false;
                }
            }
            // ... then one of the arrays is longer than the other
            xs.len() == ys.len()
        }

        (Json::Object(xs), Json::Object(ys)) => {
            for (key, value) in xs.iter() {
                match get_object_item(b, key, case_sensitive) {
                    None => return false,
                    Some(other) => {
                        if !compare(value, other, case_sensitive) {
                            return false;
                        }
                    }
                }
            }
            // doing this twice, once on a and b, so that a subset of b is not equal
            for (key, value) in ys.iter() {
                match get_object_item(a, key, case_sensitive) {
                    None => return false,
                    Some(other) => {
                        if !compare(value, other, case_sensitive) {
                            return false;
                        }
                    }
                }
            }
            true
        }

        // the discriminants matched, so this cannot happen
        _ => false,
    }
}