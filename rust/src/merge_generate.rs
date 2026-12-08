//! Task: port cJSONUtils_GenerateMergePatch / cJSONUtils_GenerateMergePatchCaseSensitive in cJSON_Utils.c.
//! Safe Rust only. Change only this file.

use crate::json::{valueint, Json};
use crate::sort;

/// A C string ends at its first NUL byte; strcmp, compare_strings and the dump all stop there.
fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

/// `strcmp` over two keys: negative, zero or positive as C would answer.
fn strcmp(a: &[u8], b: &[u8]) -> i32 {
    let (a, b) = (c_str(a), c_str(b));
    for i in 0..a.len().min(b.len()) {
        if a[i] != b[i] {
            return a[i] as i32 - b[i] as i32;
        }
    }
    a.len() as i32 - b.len() as i32
}

/// cJSON's `compare_strings` (cJSON_Utils.c) over two object keys (never NULL here):
/// 0 when equal, otherwise `strcmp` (case-sensitive) or the difference of the
/// case-folded bytes (case-insensitive). Only the sign is ever used.
fn compare_strings(string1: &[u8], string2: &[u8], case_sensitive: bool) -> i32 {
    let s1 = c_str(string1);
    let s2 = c_str(string2);
    if case_sensitive {
        return strcmp(s1, s2);
    }
    let low = |b: u8| b.to_ascii_lowercase();
    let mut i = 0usize;
    loop {
        let a = if i < s1.len() { s1[i] } else { 0 };
        let b = if i < s2.len() { s2[i] } else { 0 };
        if low(a) != low(b) {
            return low(a) as i32 - low(b) as i32;
        }
        if a == 0 {
            return 0;
        }
        i += 1;
    }
}

/// DBL_EPSILON, exactly: 2^-52.
const DBL_EPSILON: f64 = f64::from_bits(0x3cb0_0000_0000_0000);

/// cJSON's `compare_double`: |a - b| <= max(|a|, |b|) * DBL_EPSILON.
fn compare_double(a: f64, b: f64) -> bool {
    let fabs = |x: f64| if x < 0.0 { -x } else { x };
    let (fa, fb) = (fabs(a), fabs(b));
    let max_val = if fa > fb { fa } else { fb };
    let diff = fabs(a - b);
    diff <= max_val * DBL_EPSILON
}

/// cJSON_Utils.c's static `compare_json`: true when the two values are the same.
/// Numbers within DBL_EPSILON with equal saturated ints, strings by `strcmp`,
/// arrays pairwise plus a length check, objects by sorting both and walking the
/// sorted lists (keys matched with `compare_strings`); null/true/false always equal.
///
/// The C sorts the two objects **in place** (its parameters are plain `cJSON *`),
/// and that is observable: `generate_merge_patch` may duplicate or recurse into
/// these very nodes afterwards, and the sort is not idempotent. So this sorts too.
fn compare_json(a: &mut Json, b: &mut Json, case_sensitive: bool) -> bool {
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        // mismatched type
        return false;
    }
    match (&mut *a, &mut *b) {
        (Json::Number(x), Json::Number(y)) => {
            if (valueint(*x) != valueint(*y)) || (!compare_double(*x, *y)) {
                false
            } else {
                true
            }
        }
        (Json::String(x), Json::String(y)) => strcmp(x, y) == 0,
        (Json::Array(xs), Json::Array(ys)) => {
            // walk while both have an element ...
            for (x, y) in xs.iter_mut().zip(ys.iter_mut()) {
                if !compare_json(x, y, case_sensitive) {
                    return false;
                }
            }
            // ... then the lengths must match (one running past the other)
            xs.len() == ys.len()
        }
        (Json::Object(_), Json::Object(_)) => {
            // sort_object(a); sort_object(b); -- in place, as the C does.
            sort::sort_object(a, case_sensitive);
            sort::sort_object(b, case_sensitive);
            let Json::Object(am) = a else { unreachable!() };
            let Json::Object(bm) = b else { unreachable!() };
            for ((ka, va), (kb, vb)) in am.iter_mut().zip(bm.iter_mut()) {
                if compare_strings(ka, kb, case_sensitive) != 0 {
                    // missing member
                    return false;
                }
                if !compare_json(va, vb, case_sensitive) {
                    return false;
                }
            }
            // object length mismatch (one of both ran past the other)
            am.len() == bm.len()
        }
        // null, true or false
        (Json::Null, _) | (Json::True, _) | (Json::False, _) => true,
        _ => false,
    }
}

/// The merge patch cJSON generates from `from` to `to`, or None where it returns NULL.
pub fn generate_merge_patch(from: &mut Json, to: &mut Json, case_sensitive: bool) -> Option<Json> {
    // C: `if (to == NULL) return cJSON_CreateNull();` -- the harness only hands over
    // dumped values, never a NULL pointer, so there is nothing to answer here.
    if !matches!(to, Json::Object(_)) || !matches!(from, Json::Object(_)) {
        // cJSON_Duplicate(to, 1): a deep copy, which for this type is a clone.
        return Some(to.clone());
    }

    sort::sort_object(from, case_sensitive);
    sort::sort_object(to, case_sensitive);

    // Own the member lists: the recursion below needs mutable children, and the
    // C never looks at a child again after visiting it.
    let from_obj = std::mem::replace(from, Json::Object(Vec::new()));
    let to_obj = std::mem::replace(to, Json::Object(Vec::new()));
    let Json::Object(mut from_members) = from_obj else { unreachable!() };
    let Json::Object(mut to_members) = to_obj else { unreachable!() };

    let mut patch: Vec<(Vec<u8>, Json)> = Vec::new();
    let (mut fi, mut ti) = (0usize, 0usize);
    while fi < from_members.len() || ti < to_members.len() {
        let diff = if fi < from_members.len() {
            if ti < to_members.len() {
                // strcmp of the keys, whatever case_sensitive says
                strcmp(&from_members[fi].0, &to_members[ti].0)
            } else {
                -1
            }
        } else {
            1
        };

        if diff < 0 {
            // from has a value that to doesn't have -> remove
            patch.push((from_members[fi].0.clone(), Json::Null));
            fi += 1;
        } else if diff > 0 {
            // to has a value that from doesn't have -> add to patch
            patch.push((to_members[ti].0.clone(), to_members[ti].1.clone()));
            ti += 1;
        } else {
            // object key exists in both objects. compare_json takes its operands
            // mutably (it sorts objects in place) and the C never looks at a child
            // again after this, so both move out of the lists here.
            let mut vf = std::mem::replace(&mut from_members[fi].1, Json::Null);
            let mut vt = std::mem::replace(&mut to_members[ti].1, Json::Null);
            if !compare_json(&mut vf, &mut vt, case_sensitive) {
                // not identical --> generate a patch. Note the C recurses through
                // cJSONUtils_GenerateMergePatch -- case-INsensitive, even when this
                // call is case-sensitive.
                let sub = generate_merge_patch(&mut vf, &mut vt, false);
                // cJSON_AddItemToObject(patch, key, NULL) fails: a NULL sub-patch
                // adds nothing.
                if let Some(sub) = sub {
                    patch.push((to_members[ti].0.clone(), sub));
                }
            }
            // next key in the object
            fi += 1;
            ti += 1;
        }
    }

    if patch.is_empty() {
        // no patch generated
        None
    } else {
        Some(Json::Object(patch))
    }
}