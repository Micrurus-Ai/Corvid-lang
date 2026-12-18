# Lowering without a scope stack

**Date:** 2026-12-17

## What changed

Every lowering function took `scope_stack`, a list of each block's counted
locals, and pushed and popped it per block. Its only reader was the older
ownership path, which released those locals at a block's end. Since that
path was removed (`2026-12-17-one-ownership-path-in-native-code.md`), the
ownership pass drops each local itself, and the stack was written and never
read. It misled a reader into thinking a block's exit releases something.

It is removed: the parameter from every lowering function and call (about
225 places), the per-block pushes and pops, and the entries for parameters,
`let` bindings, loop variables and `parallel:` arms. 18 files, 249 lines
out.

## Why it is a pure removal

Nothing read the stack, so no emitted code changes. The commit moves no
logic and adds none.

## Tested

`cargo check --workspace --all-targets` with no warnings;
`corvid-codegen-cl --lib` 69, the full parity suite 372, `dup_drop_pipeline`
4, and the corpus (diverges only on the deliberate `should_fail` fixture).
macOS, cargo 1.98.

## Not tested

Linux and Windows, which CI runs.
