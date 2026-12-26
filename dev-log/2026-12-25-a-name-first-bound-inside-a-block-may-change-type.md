# A name first bound inside a block may change type there

Fixes main, which #1368 turned red: two native parity tests Mac added in #1364 (`crates/corvid-codegen-cl/tests/parity/rebinding.rs`) are correct programs that #1368's `E0271` refused.

## The bug

#1368 refused any name given another type inside a block, including a name first bound in that block, to catch one case: a loop body that binds a name, may `break` or `continue`, then gives the name another type, and the code after the loop reads the earlier value. That also refused

```corvid
for n in [1, 22, 333]:
    piece = n
    piece = piece.to_string() + "!"
    total = total + piece.length()
```

where `piece` is bound afresh at the top of each pass, and the same shape inside an `if`. Every path that reaches the second binding ran the first, exactly as at the top level.

## What changed

- `checker/branch_bindings.rs`: each open block notes which names held a value when it was entered (its `held_before`); `E0271` applies only to those. An `else` counts the names its `if` bound as held, so the two branches still give a name one type, and a match arm counts what earlier arms bound.
- Each `break` and `continue` (`stmt.rs` calls `note_loop_exit`) notes what the names first bound in its loop's body hold there. When the loop ends, a name whose types there differ from the body's end is marked, and a read of it is refused with the new `E0273` (`TypeErrorKind::LocalTypeDependsOnLoopExit`) through `read_local`, as `E0272` does for a `match` whose arms gave a name two types. A name that already holds several types at the exit (from an inner loop or a `match`) carries all of them.
- Bound again outside every block, or in straight-line code of a block it was first bound in, a name marked by `E0272` or `E0273` holds one type from there. Bound again inside a block it was bound before, it is still refused.
- The #1368 test of the `break` case became two: the read after the loop is refused (with `break`, with `continue`, with an inner loop, and with an outer `break` after a rebinding that came too late); with no read after the loop, a `continue` before a rebinding and a read in the same pass, or a rebinding after the loop, it checks. Mac's two parity programs are checker tests with their exact source.
- Native code (`codegen-cl/src/retyped_locals.rs`) gives a rebinding of another type a local of its own, named only later in the same block. It refused a read after the block only for a name bound before it; a name first bound in the block and read after it would have read the first binding. It now refuses both by name, since the checker accepts the second. Filed as market-readiness 350 to run it natively (first filed as 511, a number in another session's range).
- `corvid-driver`'s `native_ability` tests for a name bound before a branch or loop and retyped inside it now expect the checker's `E0271` (renamed `..._refused_by_the_checker`); a new one holds the native refusal of the first-bound case.
- Proposal, release note, learnings entry, `E0271`'s description and the grammar comment no longer say a name first bound inside a block is restricted; the proposal has an amendment section. `docs/reference/errors.md` regenerated for `E0273`.

## Decisions

- **The rule #1368 set aside as option 3, plus the one read it missed.** No join of types at the top of a loop is needed: the next pass binds a name first bound in the body before any read the checker types against it, so only the read after the loop can see what a `break` or `continue` left.
- **A new code, `E0273`, not a wider `E0272`.** The two say different things (which arms; which exit), and an error code keeps its meaning.
- **The `else` keeps its `if`'s names as held**, the conservative choice of the two: `if: x = 1; x = "s"` then `else: x = 2` is refused at the `else`, as before, instead of only at a read after. Widening it to a read-after refusal is possible later without breaking anything.

## Found

- Not checked here: how a read in a loop body of a name first bound later in the same body is typed. On the first pass it holds nothing; this change does not touch that path either way.
