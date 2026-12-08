//! The port's side of the differential check: same ops, same line format as scripts/checks/harness.c.
//! PROTECTED: tasks never change this file. A panic (a `todo!()` included) answers that one case with PANIC.

use cjson_rs::json::{dumps, hex, undumps, unhex, Json};
use cjson_rs::*;
use std::io::{BufRead, Write};

fn c_str(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(i) => &b[..i],
        None => b,
    }
}

fn answer(op: &str, f: &[Vec<u8>]) -> String {
    let cs = f.len() > 1 && f[f.len() - 1] == b"1";
    let with_nul = |b: &[u8]| {
        let mut v = b.to_vec();
        v.push(0);
        v
    };
    match op {
        "parse_number" => match parse_number::parse_number(&with_nul(&f[0]), 0) {
            Ok((d, off)) => format!("OK {:016x} {}", d.to_bits(), off),
            Err(off) => format!("ERR {}", off),
        },
        "parse_string" => match parse_string::parse_string(&with_nul(&f[0]), 0) {
            Ok((s, off)) => format!("OK {} {}", hex(c_str(&s)), off),
            Err(off) => format!("ERR {}", off),
        },
        "parse" => match parse_value::parse(&with_nul(&f[0])) {
            Ok(v) => format!("OK {}", dumps(&v)),
            Err(off) => format!("ERR {}", off),
        },
        "print_number" => match undumps(&f[0]) {
            Json::Number(d) => hex(&print_number::print_number(d)),
            _ => "FAIL".into(),
        },
        "print_string" => hex(&print_string::print_string(c_str(&f[0]))),
        "print" => hex(&print_value::print(&undumps(&f[0]), cs)),
        "minify" => hex(&minify::minify(c_str(&f[0]))),
        "compare" => (if compare::compare(&undumps(&f[0]), &undumps(&f[1]), cs) { "1" } else { "0" }).into(),
        "get" => match object_item::get_object_item(&undumps(&f[0]), c_str(&f[1]), cs) {
            Some(v) => dumps(v),
            None => "NONE".into(),
        },
        "pointer" => match pointer::get_pointer(&undumps(&f[0]), c_str(&f[1]), cs) {
            Some(v) => dumps(v),
            None => "NONE".into(),
        },
        "patch_apply" => {
            let mut doc = undumps(&f[0]);
            let st = patch_apply::apply_patches(&mut doc, &undumps(&f[1]), cs);
            format!("{} {}", st, dumps(&doc))
        }
        "patch_generate" => {
            let (mut a, mut b) = (undumps(&f[0]), undumps(&f[1]));
            dumps(&patch_generate::generate_patches(&mut a, &mut b, cs))
        }
        "merge_apply" => dumps(&merge_apply::merge_patch(undumps(&f[0]), &undumps(&f[1]), cs)),
        "merge_generate" => {
            let (mut a, mut b) = (undumps(&f[0]), undumps(&f[1]));
            match merge_generate::generate_merge_patch(&mut a, &mut b, cs) {
                Some(v) => dumps(&v),
                None => "NONE".into(),
            }
        }
        "sort" => {
            let mut a = undumps(&f[0]);
            sort::sort_object(&mut a, cs);
            dumps(&a)
        }
        other => panic!("unknown op {}", other),
    }
}

fn main() {
    let op = std::env::args().nth(1).expect("usage: harness <op>");
    std::panic::set_hook(Box::new(|_| {}));
    let stdin = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for line in stdin.lock().split(b'\n') {
        let line = line.unwrap();
        let fields: Vec<Vec<u8>> = line.split(|&c| c == b'\t').map(unhex).collect();
        let op2 = op.clone();
        let r = std::panic::catch_unwind(move || answer(&op2, &fields)).unwrap_or_else(|_| "PANIC".into());
        writeln!(out, "{}", r).unwrap();
    }
}
