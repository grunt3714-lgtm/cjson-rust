# cjson-rust

[cJSON](https://github.com/DaveGamble/cJSON) 1.7.18 is a small C JSON library used in a lot of firmware, daemons and
embedded code. This project ports it to **safe Rust**, one function at a time, and proves each piece behaves exactly
like the C original.

## How a port is judged

The C original in `reference/` is the specification. `scripts/checks/diff.py <feature>`:

1. builds the C reference (`reference/` + `scripts/checks/harness.c`) and the Rust harness (`rust/`);
2. generates the feature's cases from a pinned seed, plus cJSON's own test inputs and the JSON Patch test suite;
3. asks both the same questions and compares every answer **byte for byte**: values, error offsets, status codes,
   printed text;
4. refuses a port that isn't safe, self-contained Rust (no `unsafe`, processes, files, FFI, `include_bytes!`, build
   scripts or dependencies).

`--show K` prints case K: the input, cJSON's answer and yours. `--all` checks every finished feature (files still
holding `todo!()` are skipped). `--seeds lo-hi` checks the whole port on more seeds: the seed ladder.

## Layout

| Path | What | Who changes it |
|---|---|---|
| `reference/` | cJSON 1.7.18 (MIT, see `reference/LICENSE`) | nobody (protected) |
| `scripts/checks/` | the checker, the C harness, the corpus | nobody (protected) |
| `rust/src/json.rs`, `lib.rs`, `bin/harness.rs` | the value type, the dump format, the Rust harness | nobody (protected) |
| `rust/src/<feature>.rs` | one task each: a `todo!()` with a fixed signature | the task's agent |
| `rust/SEEDS.txt` | seed ranges the port has been checked on | seed-ladder tasks |

The value type is `json::Json`. Strings and keys are bytes (`Vec<u8>`), because cJSON passes bytes through
untouched; objects keep member order and duplicate keys. See `DUMP.md` for how values travel between the two
harnesses.

## Needs

gcc, python3 and a stable Rust toolchain (`cargo build --offline` must work: there are no dependencies).

## Licence

MIT for this project; cJSON is MIT, Copyright (c) 2009-2017 Dave Gamble and cJSON contributors.
