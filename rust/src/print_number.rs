//! Task: port print_number() in cJSON.c.
//! Safe Rust only. Change only this file.

use crate::json::valueint;

/// The bytes cJSON prints for a number item holding `d` (valueint = crate::json::valueint(d)).
pub fn print_number(d: f64) -> Vec<u8> {
    if d.is_nan() || d.is_infinite() {
        return b"null".to_vec();
    }
    let vi = valueint(d);
    if d == vi as f64 {
        // sprintf("%d", item->valueint)
        return vi.to_string().into_bytes();
    }
    // Try 15 decimal places of precision to avoid nonsignificant nonzero digits
    let mut s = c_g(d, 15);
    // sscanf("%lg") of what we printed; if it doesn't read back as 1 value, or the
    // values aren't close, print with 17 decimal places of precision.
    // The string we generated is always a valid decimal number, so parse cannot fail.
    let test: f64 = s.parse().unwrap_or(f64::INFINITY);
    if !compare_double(test, d) {
        s = c_g(d, 17);
    }
    s.into_bytes()
}

/// securely comparison of floating-point variables (C's compare_double).
fn compare_double(a: f64, b: f64) -> bool {
    let max_val = if a.abs() > b.abs() { a.abs() } else { b.abs() };
    (a - b).abs() <= max_val * f64::EPSILON
}

/// The bytes C's `sprintf("%1.<prec>g", d)` would produce (C locale, no locale decimal
/// point to replace). `d` must be finite and non-zero.
fn c_g(d: f64, prec: usize) -> String {
    let neg = d.is_sign_negative();
    let a = d.abs();
    // Correctly-rounded scientific notation with `prec` significant digits; the
    // exponent it reports is the exponent of the rounded value, exactly what
    // C's %g uses to choose between %e and %f style.
    let es = format!("{:.*e}", prec - 1, a);
    let (mant, exp) = es.split_once('e').expect("LowerExp always has an exponent");
    let x: i32 = exp.parse().expect("exponent is an integer");
    let digits: String = mant.chars().filter(|&c| c != '.').collect();

    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if x < -4 || x >= prec as i32 {
        // %e style: one digit, fractional part (trailing zeros removed), e<sign><at least two exponent digits>
        out.push_str(&digits[..1]);
        if prec > 1 {
            let frac = trim_trailing_zeros(&digits[1..]);
            if !frac.is_empty() {
                out.push('.');
                out.push_str(frac);
            }
        }
        out.push('e');
        out.push(if x < 0 { '-' } else { '+' });
        let ax = x.unsigned_abs();
        if ax < 10 {
            out.push('0');
        }
        out.push_str(&ax.to_string());
    } else {
        // %f style with prec significant digits, trailing zeros and the point removed
        let s = format!("{:.*}", (prec as i32 - 1 - x) as usize, a);
        let s = match s.find('.') {
            Some(dot) => {
                let t = trim_trailing_zeros(&s[dot + 1..]);
                if t.is_empty() {
                    s[..dot].to_string()
                } else {
                    format!("{}.{}", &s[..dot], t)
                }
            }
            None => s,
        };
        out.push_str(&s);
    }
    out
}

fn trim_trailing_zeros(s: &str) -> &str {
    let end = s.trim_end_matches('0').len();
    &s[..end]
}