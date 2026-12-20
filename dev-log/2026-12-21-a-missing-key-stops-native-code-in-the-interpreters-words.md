# A missing map key stops native code in the interpreter's words

Native code's half of [a missing key in a map compound says so](2026-12-21-a-missing-key-in-a-map-compound-says-so.md).

## What changed

- The sentence is written once, in `corvid-runtime`'s `missing_map_key::sentence`. The interpreter's `MissingMapKey` error calls it, and so do the two native stops in `ffi_bridge/outage.rs`. They replace the two "hold missing key" functions: each now holds the stop for a host inside a library call, or stops the program with `corvid: runtime error:` and the sentence. `ordered_map.c` no longer writes a message of its own. It calls the runtime and returns 0 when the stop was held.
- A key is shown as the interpreter shows a value. How text is shown (in double quotes, with `"`, `\`, a new line and a tab escaped) was copied twice in the interpreter, in `value/display.rs` and `repl_display.rs`. It is now one function, `corvid_runtime::shown_text::shown_text`, which both of those and native code's stop call. Both copies were the same, so what `print` and the REPL show does not change.

## Why this design

Native code's missing-key message lived in C and in Rust, in four places, apart from the interpreter's. Putting the sentence in the runtime, which both engines already link, means the next rewording changes both at once. Having C call Rust for the stop (and not format the key itself) puts the escaping of a text key in one place.

## Tested

- `parity::int_and_bool_maps::a_missing_key_in_a_compound_assignment_stops_both_engines_with_one_sentence`: one program with an `Int` key and one with a text key holding a quote, each run on both engines. Each must stop with the whole sentence, after `corvid: runtime error:` in native code. Seen failing before the native change (native said the old sentence) and passing after.
- `cdylib_catalog`: `tally` returns the new sentence to the host as a runtime error. All 31 pass when run one at a time. Run in parallel on this machine, 10 failed, and each passes when run alone. Without this change, one of them (`corvid_abi_verify...`) passed alone; it was not run in parallel without the change.
- `corvid-runtime` unit tests, 869, including new tests for the sentence and for how text is shown. `corvid-vm`, 332. Desktop's `a_missing_key_in_a_map_compound`. `cargo check --workspace --all-targets`.

## Not tested

- The `Decimal` map case on this branch, since #1071 is not on it yet. Its test still holds only that both engines stop and name the key, and it is tightened once both are on `main`.
- A `Bool`-keyed map with a missing key. It goes through the same function as `Int`, shown as `true` or `false`.
