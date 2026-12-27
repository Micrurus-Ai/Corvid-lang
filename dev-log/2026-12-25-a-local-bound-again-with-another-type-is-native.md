# A local bound again with another type is native

`word = 1` then `word = "a" + "b"` then `return word == "ab"` checks and runs on the interpreter. Built, the program was killed by a signal with no output (readiness item 481, found by the other session).

## The cause

Native code keeps one slot per local, and the code generator assumes a local keeps one type. Lowering, the ownership analysis and the loop analysis each read a local's type from its bindings. Lowering refused a rebinding only when the machine type changed. An `Int` and a `String` are both one 64-bit word, so the second binding reused the slot. Its ownership step then released the number `1` as if it were text, which crashed the program. `Int` to `Bool` changes the machine type, so it failed to build with "typechecker should have caught this", though the checker is right to allow it.

## What changed

- A new pass in the code generator, `retyped_locals`, runs before the ownership analysis. A rebinding whose value native code holds differently (another machine type or another ownership rule) gets a fresh local. Every later mention of the name in the same block names the fresh one. Every later pass then sees one type per local, which each already assumes. A function made before the rebinding keeps the value it captured.
- `corvid_ir::for_each_local_mut` visits every place a statement names a local: bindings, reads, assignments, patterns, lambda parameters, loop variables, parallel arms, caught failures and replay captures. Its matches are exhaustive, so a new statement or expression kind cannot compile until its locals are visited. A rename can never miss one silently.
- Two places cannot be renamed, because which binding a later read sees depends on the path the run took: a local given another type inside a branch and read after the branch, and a local bound before a loop and given another type inside it. `corvid build` refuses both by name, from the pass's own check (`retyped_locals::refusal`), so the scan and the lowering cannot disagree. The refusal says to give the new value its own name.
- Lowering's old check stays as a guard. Its comment now says a type change there would be a bug in the pass.

## Alternatives considered

- **Compare the Corvid types in lowering and give a changed binding a new slot there.** This fixes lowering only. The ownership analysis keys on the local and would still treat the old number as text to release, and the loop analysis would carry the wrong type. A rename before them all fixes every consumer at once.
- **Have the resolver give each rebinding a new local.** The resolver runs before types are known, so it cannot tell a rebinding of the same type, which must stay one local for loops to carry it, from one of another type.
- **Refuse every rebinding of another type natively.** That is a narrowing of something the interpreter runs, where a rename runs it exactly.

## Found

The checker gives `word` its new type after a branch that rebinds it, though the run may not have taken the branch. `word = 1`, `if flag: word = "a" + "b"`, `return word` in an agent declared `-> String` passes `corvid check`. With `flag` false, the interpreter returns the number `1`. Native code refuses this case by name. The checker's answer is the checker's to fix, and the other session has been told.

## Tested

- `cargo test -p corvid-codegen-cl --test parity rebinding`: 9 tests on the interpreter and as a binary, each compared, with the leak check. Covered: `Int` to `String` (crashed before), `String` to `Int`, a local retyped twice, a parameter rebound, `Int` to `Bool` (failed to build before), a rebinding in a branch read inside it, one in a loop body for a local bound there, a lambda made before the rebinding, and a `None` filled in inside a branch and read after it. Six failed before the change.
- `cargo test -p corvid-driver --lib native_ability`: the four new tests pass. One test fails, as it does on `main` before #1358 lands.
- `cargo test -p corvid-codegen-cl`: every suite passed, 460 parity tests among them.
- `cargo check --workspace --all-targets`: clean.

## A first version refused too much

The first push compared types exactly, so `summary = None` and then `summary = Some(meaning)` in a branch was refused as another type. Native code always ran it, and CI's embedding-column tests (`native_embedding_columns`) caught it. A binding the checker could not fully type on its own and one that fills it in are now one local, by the checker's own rule (`is_assignable_to`). A parity test and a driver test hold it, and `cargo test -p corvid-driver --features local-models --test native_embedding_columns` passes (3).

## Not tested

The interpreter's own suites: nothing on the interpreter changed.
