# Every parity program passes the gate `corvid build` uses

Readiness item 549, filed by Desktop after #1416. A parity test compiled its program straight to a binary and skipped the driver's check of what native code runs (`native_ability`). So a feature could pass parity while `corvid build` refused every program that used it. That is how `split_by`, `merge` and `ordered_by` went refused after #1402.

## What changed

- **`parity.rs` builds through a gate.** Its own `build_native_to_disk` first asks `corvid_driver::native_ability_with_tools`, the question `corvid build` asks, with a tools library when the test links one, as `--with-tools-lib` does. A program the gate refuses fails its test with the gate's words. Every parity file builds through it.
- **A guard test.** `no_parity_file_builds_around_the_gate` fails a parity file that calls the code generator's builder itself.
- `native_ability_with_tools` is now public, so the harness asks exactly what `corvid build --with-tools-lib` asks. `corvid-codegen-cl`'s tests now depend on `corvid-driver`.

## What the gate found

Turned on, the gate refused 69 parity programs:

- 65 call a test tool from the tools library the harness links. The gate had been asked without a library. Asking as `--with-tools-lib` does cleared them.
- **A `match` on `FailureKind`** (two programs in `outages`). Code generation rewrites `FailureKind` into an ordinary sum before lowering, so it lowers the match. The driver asks `supports_match` before that rewrite, where `FailureKind` was not listed. `corvid build` refused a program that matches on a caught failure's kind. It is now listed, as `Conflict` already is.
- **`to_json()` on a `TextChunk`** (`text`). It is the same pattern: the JSON-form rule answered for the record after the rewrite, but not for `TextChunk` before it. It now answers as it already does for `Response`, `Conflict` and a model's outputs.
- One file, `refinements.rs`, called the builder by its full path, and the guard caught it. So did `crypto.rs`.

## Decisions

- **Fix each gap in the rule both sides ask, not in the gate.** `supports_match` and `native_json_encodable_type` are the one rule the gate and the backend share. Each now answers for the type before its rewrite, beside the cases it already did.
- **The wider fix is filed, not done here.** The gate judges the program before code generation's rewrites, so every shared rule has to answer twice. Judging the rewritten program would end that, but it changes many of the gate's rules and messages at once. It is filed as 364.

## Tested

- The whole parity suite through the gate: 485 passed. With the gate on and nothing else changed, it was 416 passed and 69 failed.
- `corvid-codegen-cl` lib 78 and `corvid-driver` lib 325.
- The guard test, and the three programs it found, now pass.

## Not tested

- No CLI test builds a `FailureKind` match or a `TextChunk.to_json()` program with `corvid build` by hand. The parity tests now hold that the gate takes them, which is the question `corvid build` asks.
