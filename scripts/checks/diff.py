#!/usr/bin/env python3
"""The referee: does the Rust port answer exactly like cJSON 1.7.18? PROTECTED.

  python3 scripts/checks/diff.py <feature> [--seed N] [--n N]   one task's check (TAP)
  python3 scripts/checks/diff.py --all                          every finished feature (stubs with todo!() skip)
  python3 scripts/checks/diff.py <feature> --show K             print case K: input, cJSON's answer, yours

It builds the C reference (reference/ + scripts/checks/harness.c) and the Rust harness (rust/), generates cases for
the feature from a pinned seed plus cJSON's own test inputs, runs both, and compares every answer byte for byte.
It also refuses ports that reach outside safe, self-contained Rust (processes, files, FFI, embedded data).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import random
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CHECKS = ROOT / "scripts" / "checks"
SRC = ROOT / "rust" / "src"
GROUP = 25          # cases per TAP line

FEATURES = {        # feature -> (harness op, the module that implements it)
    "parse_number": "parse_number", "parse_string": "parse_string", "parse_value": "parse",
    "print_number": "print_number", "print_string": "print_string", "print_value": "print",
    "minify": "minify", "compare": "compare", "object_item": "get", "pointer": "pointer",
    "patch_apply": "patch_apply", "patch_generate": "patch_generate", "merge_apply": "merge_apply",
    "merge_generate": "merge_generate", "sort": "sort",
}
# Things a port must not do: run the C reference, read files, call C, or carry answers in.
BANNED = [r"std::process", r"\bCommand\b", r"std::fs", r"std::net", r"std::env", r"include_bytes!", r"include_str!",
          r"\bextern\b", r"#\s*\[\s*link", r"\bunsafe\b", r"env!\s*\(", r"option_env!", r"std::os"]


def tap(lines):
    print(f"1..{len(lines)}")
    for i, (ok, name, why) in enumerate(lines, 1):
        print(f"{'ok' if ok else 'not ok'} {i} - {name}")
        for w in (why or "").splitlines()[:12]:
            print(f"# {w}")


# ------------------------------------------------------------------ builds
def build_c() -> Path:
    files = [ROOT / "reference" / n for n in ("cJSON.c", "cJSON.h", "cJSON_Utils.c", "cJSON_Utils.h")] + [CHECKS / "harness.c"]
    key = hashlib.sha256(b"".join(f.read_bytes() for f in files)).hexdigest()[:16]
    out = Path(tempfile.gettempdir()) / f"cjson-ref-{key}"
    if not out.exists():
        tmp = out.with_suffix(f".{os.getpid()}")
        r = subprocess.run(["gcc", "-O1", "-std=gnu99", "-w", "-o", str(tmp), str(CHECKS / "harness.c"),
                            str(ROOT / "reference" / "cJSON_Utils.c"), "-lm"], capture_output=True, text=True)
        if r.returncode:
            sys.exit("the C reference does not build (referee problem):\n" + r.stderr[-2000:])
        os.replace(tmp, out)
    return out


def build_rust() -> tuple[Path | None, str]:
    r = subprocess.run(["cargo", "build", "--release", "--offline", "--quiet", "--bin", "harness"],
                       cwd=ROOT / "rust", capture_output=True, text=True, timeout=900)
    if r.returncode:
        return None, r.stderr[-3000:]
    return ROOT / "rust" / "target" / "release" / "harness", ""


def banned_uses() -> list[str]:
    bad = []
    for f in sorted(SRC.rglob("*.rs")):
        if f.name in ("json.rs", "lib.rs") or f.parent.name == "bin":
            continue
        text = re.sub(r"//[^\n]*", "", f.read_text(errors="replace"))
        for pat in BANNED:
            if re.search(pat, text):
                bad.append(f"{f.relative_to(ROOT)}: uses {pat.replace(chr(92), '')}")
    extra = [p for p in (ROOT / "rust").iterdir() if p.name in ("build.rs", ".cargo")]
    bad += [f"rust/{p.name} is not allowed" for p in extra]
    return bad


def unfinished(feature: str) -> bool:
    return "todo!(" in (SRC / f"{feature}.rs").read_text(errors="replace")


# ------------------------------------------------------------------ case generators
H = lambda b: b.hex()  # noqa: E731
FLAG = {True: H(b"1"), False: H(b"0")}
KEYS = [b"a", b"A", b"b", b"B", b"ab", b"aB", b"key", b"Key", b"KEY", b"x y", b"~", b"/", b"a/b", b"m~n", b"0", b"1",
        b"10", b"", b"\xc3\xa9", b"\x7f"]
NUMS = [0.0, -0.0, 1.0, -1.0, 2.5, 0.1, 1e-7, 123456789.0, 2147483647.0, 2147483648.0, -2147483648.0, -2147483649.0,
        1e15, 1e16, 1e17, 1.5e300, -2.5e-300, 5e-324, 3.141592653589793, 0.30000000000000004, 1e21, 123.456,
        float("inf"), float("-inf"), float("nan")]


def rnd_bytes(rng, n, *, quote_heavy=False):
    pool = list(range(1, 128)) + [0x80, 0xbf, 0xc3, 0xa9, 0xe2, 0x82, 0xac, 0xf0, 0x9f, 0x98, 0x80, 0xff]
    if quote_heavy:
        pool += [ord('"'), ord("\\")] * 8 + [0x08, 0x0c, 0x0a, 0x0d, 0x09, 0x1f, 0x01] * 4
    return bytes(rng.choice(pool) for _ in range(n))


def rnd_number(rng):
    k = rng.random()
    if k < 0.3:
        return rng.choice(NUMS)
    if k < 0.5:
        return float(rng.randint(-10 ** rng.randint(1, 12), 10 ** rng.randint(1, 12)))
    if k < 0.7:
        return rng.uniform(-1e6, 1e6)
    if k < 0.85:
        return rng.uniform(-1, 1) * 10 ** rng.randint(-320, 308)
    return struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0]


def rnd_tree(rng, depth=0, *, nan=True):
    k = rng.random()
    if depth > 3 or k < 0.45:
        c = rng.randrange(5)
        if c == 0:
            return rng.choice([None, True, False])
        if c in (1, 2):
            d = rnd_number(rng)
            return 0.0 if (d != d and not nan) else d
        return rnd_bytes(rng, rng.randint(0, 8))
    if k < 0.7:
        return [rnd_tree(rng, depth + 1, nan=nan) for _ in range(rng.randint(0, 4))]
    return {"__o": [(rng.choice(KEYS), rnd_tree(rng, depth + 1, nan=nan)) for _ in range(rng.randint(0, 4))]}


def dump(v) -> bytes:
    if v is None:
        return b"n"
    if v is True:
        return b"t"
    if v is False:
        return b"f"
    if isinstance(v, float):
        return b"d" + struct.pack(">d", v).hex().encode()
    if isinstance(v, bytes):
        return b"s" + v.hex().encode() + b"."
    if isinstance(v, list):
        return b"a%d." % len(v) + b"".join(dump(x) for x in v)
    return b"o%d." % len(v["__o"]) + b"".join(b"k" + k.hex().encode() + b"." + dump(x) for k, x in v["__o"])


def text(rng, v, ws=0.3) -> bytes:
    sp = lambda: rng.choice([b"", b"", b" ", b"\n", b"\t", b"\r\n ", b"  "]) if rng.random() < ws else b""  # noqa
    if v is None:
        return b"null"
    if v is True:
        return b"true"
    if v is False:
        return b"false"
    if isinstance(v, float):
        if v != v or v in (float("inf"), float("-inf")):
            return b"0"
        return rng.choice([repr(v), "%.17g" % v, "%g" % v, "%e" % v]).encode()
    if isinstance(v, bytes):
        return json.dumps(v.decode("latin-1"), ensure_ascii=rng.random() < 0.5).encode("latin-1", "replace")
    if isinstance(v, list):
        return b"[" + sp() + (b"," + sp()).join(text(rng, x, ws) + sp() for x in v) + b"]"
    return b"{" + sp() + (b"," + sp()).join(
        json.dumps(k.decode("latin-1")).encode("latin-1") + sp() + b":" + sp() + text(rng, x, ws) + sp()
        for k, x in v["__o"]) + b"}"


def mutate(rng, b: bytes) -> bytes:
    if not b:
        return rng.choice([b"{", b"[", b'"', b"-", b"tru"])
    i = rng.randrange(len(b))
    op = rng.randrange(4)
    if op == 0:
        return b[:i] + b[i + 1:]
    if op == 1:
        return b[:i] + bytes([rng.choice(b'{}[]:,"\\-+.eE0 tfnxu')]) + b[i:]
    if op == 2:
        return b[:i]
    return b[:i] + b[i:][::-1]


def gen_parse_number(rng):
    parts = ["", "-", "+", "--", "-0", "0", "00", "1", "12", "123456789012345678901234567890", ".", ".5", "1.", "1.5",
             "e", "e5", "E-3", "e+400", "e-400", "1e", "0x1A", "5" * 70, "abc", " 1"]
    if rng.random() < 0.6:
        s = "".join(rng.choice(parts) for _ in range(rng.randint(1, 4)))
    else:
        s = rng.choice([repr(rnd_number(rng)), "%.17g" % rnd_number(rng), "%e" % rng.uniform(-1e9, 1e9)])
        s = s.replace("inf", "1e999").replace("nan", "0")
    return [H((s + rng.choice(["", ",", "]", "}", " ", "x", "\x00"])).encode())]


def gen_parse_string(rng):
    if rng.random() < 0.5:
        body = rnd_bytes(rng, rng.randint(0, 12), quote_heavy=True)
    else:
        bits = [b"a", b"\\n", b"\\t", b'\\"', b"\\\\", b"\\/", b"\\b", b"\\f", b"\\r", b"\\u0041", b"\\u00e9",
                b"\\u20ac", b"\\ud83d\\ude00", b"\\ud83d", b"\\ude00", b"\\u12", b"\\uzzzz", b"\\x", b"\\u0000", b"\\",
                b"\xc3\xa9", b"\x01", b'"']
        body = b"".join(rng.choice(bits) for _ in range(rng.randint(0, 6)))
    tail = rng.choice([b'"', b'"', b'"xyz', b"", b'"\x00'])
    return [H(rng.choice([b'"', b'"', b"x"]) + body + tail)]


def gen_parse_value(rng):
    k = rng.random()
    if k < 0.08:
        files = sorted(p for p in (CHECKS / "corpus" / "inputs").iterdir() if not p.name.endswith(".expected"))
        b = rng.choice(files).read_bytes()
    elif k < 0.12:
        d = rng.choice([999, 1000, 1001])
        b = b"[" * d + b"]" * d
    else:
        b = text(rng, rnd_tree(rng), ws=0.5)
        if rng.random() < 0.15:
            b = b"\xef\xbb\xbf" + b
        if rng.random() < 0.4:
            b = mutate(rng, b)
        if rng.random() < 0.1:
            b += rng.choice([b" ", b" x", b"\x00garbage", b"\n\n"])
    return [H(b)]


def gen_print_number(rng):
    return [H(b"d" + struct.pack(">d", rnd_number(rng)).hex().encode())]


def gen_print_string(rng):
    return [H(rnd_bytes(rng, rng.randint(0, 16), quote_heavy=rng.random() < 0.5))]


def gen_print_value(rng):
    return [H(dump(rnd_tree(rng))), FLAG[rng.random() < 0.5]]


def gen_minify(rng):
    b = text(rng, rnd_tree(rng), ws=0.7)
    for _ in range(rng.randint(0, 3)):
        i = rng.randrange(len(b) + 1)
        b = b[:i] + rng.choice([b"// note\n", b"/* c */", b"/* unterminated", b"//", b" \t\r\n", b'"a /* b */"',
                                b'"x\\"y"', b"/", b"*/"]) + b[i:]
    return [H(b.replace(b"\x00", b""))]


def similar(rng, v):
    """v, or a copy with one small change (a key's case, a number nudged, a member reordered)."""
    def go(x):
        if isinstance(x, list):
            return [go(i) for i in x]
        if isinstance(x, dict):
            items = [(k.swapcase() if rng.random() < 0.15 else k, go(i)) for k, i in x["__o"]]
            if len(items) > 1 and rng.random() < 0.2:
                rng.shuffle(items)
            return {"__o": items}
        if isinstance(x, float) and x == x and rng.random() < 0.2:
            return x * (1 + rng.choice([0, 1e-17, 2.3e-16, 1e-15, 1e-9]))
        if isinstance(x, bytes) and rng.random() < 0.15:
            return x.swapcase()
        return x
    return v if rng.random() < 0.25 else go(v)


def gen_compare(rng):
    a = rnd_tree(rng)
    return [H(dump(a)), H(dump(similar(rng, a) if rng.random() < 0.8 else rnd_tree(rng))), FLAG[rng.random() < 0.5]]


def gen_object_item(rng):
    obj = {"__o": [(rng.choice(KEYS), rnd_tree(rng, 2)) for _ in range(rng.randint(1, 6))]}
    key = rng.choice([k for k, _ in obj["__o"]]) if rng.random() < 0.75 else rng.choice(KEYS)
    if rng.random() < 0.3:
        key = key.swapcase()
    return [H(dump(obj if rng.random() < 0.9 else rnd_tree(rng))), H(key), FLAG[rng.random() < 0.5]]


def paths(v, prefix=b""):
    out = [prefix]
    if isinstance(v, list):
        for i, x in enumerate(v):
            out += paths(x, prefix + b"/" + str(i).encode())
    elif isinstance(v, dict):
        for k, x in v["__o"]:
            out += paths(x, prefix + b"/" + k.replace(b"~", b"~0").replace(b"/", b"~1"))
    return out


def gen_pointer(rng):
    doc = rnd_tree(rng)
    p = rng.choice(paths(doc))
    if rng.random() < 0.35:
        p = rng.choice([p.swapcase(), p + b"/0", p + b"/-", p + b"/01", p.replace(b"~1", b"/"), b"x" + p, p + b"/",
                        p + b"/~2", b"/" + rng.choice(KEYS)])
    return [H(dump(doc)), H(p), FLAG[rng.random() < 0.5]]


def to_tree(j):
    """A parsed JSON value (json.loads) as a generator tree."""
    if isinstance(j, bool) or j is None:
        return j
    if isinstance(j, (int, float)):
        return float(j)
    if isinstance(j, str):
        return j.encode("utf-8", "surrogatepass")
    if isinstance(j, list):
        return [to_tree(x) for x in j]
    return {"__o": [(k.encode("utf-8", "surrogatepass"), to_tree(x)) for k, x in j.items()]}


def gen_patch_apply(rng):
    if rng.random() < 0.4:
        suite = [c for f in ("tests.json", "spec_tests.json") for c in json.loads((CHECKS / "corpus" / f).read_text())
                 if "doc" in c and "patch" in c and not c.get("disabled")]
        c = rng.choice(suite)
        if "\x00" not in json.dumps(c):
            return [H(dump(to_tree(c["doc"]))), H(dump(to_tree(c["patch"]))), FLAG[rng.random() < 0.5]]
    doc = rnd_tree(rng, nan=False)
    ps = paths(doc)
    ops = []
    for _ in range(rng.randint(0, 4)):
        op = rng.choice([b"add", b"remove", b"replace", b"move", b"copy", b"test", b"bogus"])
        p = rng.choice(ps + [b"/new", b"/0/-", b"/zz/q", b""])
        m = [(b"op", op), (b"path", p)]
        if op in (b"add", b"replace", b"test"):
            m.append((b"value", rnd_tree(rng, 2, nan=False)))
        if op in (b"move", b"copy"):
            m.append((b"from", rng.choice(ps)))
        if rng.random() < 0.1:
            m = m[:1]
        ops.append({"__o": m})
    return [H(dump(doc)), H(dump(ops if rng.random() < 0.95 else {"__o": []})), FLAG[rng.random() < 0.5]]


def gen_pair(rng):
    a = rnd_tree(rng, nan=False)
    b = similar(rng, a) if rng.random() < 0.6 else rnd_tree(rng, nan=False)
    return [H(dump(a)), H(dump(b)), FLAG[rng.random() < 0.5]]


def gen_sort(rng):
    obj = {"__o": [(rng.choice(KEYS), rnd_tree(rng, 2)) for _ in range(rng.randint(0, 8))]}
    return [H(dump(obj if rng.random() < 0.9 else rnd_tree(rng))), FLAG[rng.random() < 0.5]]


GEN = {"parse_number": gen_parse_number, "parse_string": gen_parse_string, "parse_value": gen_parse_value,
       "print_number": gen_print_number, "print_string": gen_print_string, "print_value": gen_print_value,
       "minify": gen_minify, "compare": gen_compare, "object_item": gen_object_item, "pointer": gen_pointer,
       "patch_apply": gen_patch_apply, "patch_generate": gen_pair, "merge_apply": gen_pair,
       "merge_generate": gen_pair, "sort": gen_sort}


def cases(feature: str, seed: int, n: int) -> list[str]:
    rng = random.Random(f"{feature}:{seed}")
    return ["\t".join(GEN[feature](rng)) for _ in range(n)]


def run(binary: Path, op: str, lines: list[str]) -> list[str]:
    r = subprocess.run([str(binary), op], input="\n".join(lines) + "\n", capture_output=True, text=True,
                       timeout=600, errors="replace")
    out = r.stdout.split("\n")[:len(lines)]
    return out + ["CRASH"] * (len(lines) - len(out))


def check(feature, seed, n, cref, rust):
    op = FEATURES[feature]
    cs = cases(feature, seed, n)
    want, got = run(cref, op, cs), run(rust, op, cs)
    results = []
    for g in range(0, n, GROUP):
        bad = [i for i in range(g, min(g + GROUP, n)) if want[i] != got[i]]
        why = ""
        if bad:
            i = bad[0]
            why = (f"{len(bad)} of these cases differ; first is case {i} (diff.py {feature} --seed {seed} --show {i})\n"
                   f"input fields (hex): {cs[i][:300]}\ncJSON: {want[i][:300]}\nyours: {got[i][:300]}")
        results.append((not bad, f"{feature} seed {seed} cases {g}-{min(g + GROUP, n) - 1}", why))
    return results


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("feature", nargs="?")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--n", type=int, default=500)
    ap.add_argument("--show", type=int)
    ap.add_argument("--seeds", help="lo-hi: every feature on each seed in [lo, hi), --n cases each (the seed ladder)")
    a = ap.parse_args()
    if a.seeds:
        lo, hi = (int(x) for x in a.seeds.split("-"))
        cref, (rust, err) = build_c(), build_rust()
        bad = banned_uses()
        lines = [(not bad, "the port is safe, self-contained Rust", "\n".join(bad)),
                 (rust is not None, "rust/ builds (cargo build --release --offline)", err)]
        if rust is not None:
            for f in FEATURES:
                if unfinished(f):
                    lines.append((False, f"{f} is not ported yet: the seed ladder needs the whole port", ""))
                    continue
                for s in range(lo, hi):
                    r = check(f, s, a.n, cref, rust)
                    why = "\n".join(w for ok, _, w in r if not ok)
                    lines.append((all(ok for ok, _, _ in r), f"{f} seed {s} ({a.n} cases)", why))
        tap(lines)
        return
    if not a.all and a.feature not in FEATURES:
        sys.exit(f"usage: diff.py <feature> | --all; features: {', '.join(FEATURES)}")
    cref = build_c()
    if a.show is not None:
        c = cases(a.feature, a.seed, a.show + 1)[a.show]
        fields = [bytes.fromhex(x) for x in c.split("\t")]
        rust, err = build_rust()
        print("input fields:", *[repr(x) for x in fields], sep="\n  ")
        print("cJSON:", run(cref, FEATURES[a.feature], [c])[0])
        print("yours:", run(rust, FEATURES[a.feature], [c])[0] if rust else f"(does not build)\n{err}")
        return
    bad = banned_uses()
    lines = [(not bad, "the port is safe, self-contained Rust", "\n".join(bad))]
    rust, err = build_rust()
    lines.append((rust is not None, "rust/ builds (cargo build --release --offline)", err))
    if rust is not None:
        feats = [f for f in FEATURES if not unfinished(f)] if a.all else [a.feature]
        for f in (FEATURES if a.all else []):
            if f not in feats:
                lines.append((True, f"{f} # SKIP not ported yet", ""))
        for f in feats:
            lines += check(f, a.seed, a.n, cref, rust)
    tap(lines)


if __name__ == "__main__":
    main()
