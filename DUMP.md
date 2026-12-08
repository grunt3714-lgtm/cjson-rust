# The case format (protected)

`harness <op>` (C: `scripts/checks/harness.c`, Rust: `rust/src/bin/harness.rs`) reads one case per line on stdin.
Fields are separated by a tab and every field is hex-encoded bytes. It writes one answer line per case.

## Values: the dump format

| Value | Dump |
|---|---|
| null, true, false | `n`, `t`, `f` |
| number | `d` + the 16 hex digits of the IEEE-754 bits (`d3ff0000000000000` is 1.0) |
| string | `s` + hex of the bytes + `.` (C strings: only the bytes before the first NUL) |
| array | `a` + count + `.` + each item |
| object | `o` + count + `.` + each member as `k` + hex of the key + `.` + its value |

## Ops

| Op | Fields | Answer |
|---|---|---|
| `parse_number` | text | `OK <bits> <offset after>` or `ERR <offset>` |
| `parse_string` | text (starts at the quote) | `OK <hex bytes> <offset after>` or `ERR <offset>` |
| `parse` | text | `OK <dump>` or `ERR <error offset>` (require_null_terminated) |
| `print_number` | dump of a number | hex of the printed bytes |
| `print_string` | bytes | hex of the printed bytes |
| `print` | dump, flag (1 = formatted) | hex of the printed bytes |
| `minify` | text | hex of the minified text |
| `compare` | dump, dump, flag (1 = case-sensitive) | `1` or `0` |
| `get` | dump, key, flag | dump of the member, or `NONE` |
| `pointer` | dump, pointer, flag | dump, or `NONE` |
| `patch_apply` | dump, dump of the patches, flag | `<status> <dump of the document afterwards>` |
| `patch_generate` | dump, dump, flag | dump of the patches |
| `merge_apply` | dump, dump, flag | dump of the result |
| `merge_generate` | dump, dump, flag | dump, or `NONE` |
| `sort` | dump, flag | dump of the sorted value |

Text inputs reach the parsers as cJSON sees them: the bytes followed by one 0 byte. A panic in the port answers that
case with `PANIC`.
