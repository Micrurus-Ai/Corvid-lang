# `unwrap_or` runs in native code

2026-12-16. Fixes issue #714; part of #690.

## What changed

`.unwrap_or(fallback)` on an `Option` or a `Result` was refused by the native check, so a program that read a map with a fallback ran on the interpreter. `std/ui.cor` does it in three places. It now runs natively:

```corvid
row = rows[name].unwrap_or([])
low = row[1].parse_int().unwrap_or(0)
```

- `corvid_codegen_cl::native_unwrap_or` is the one question, asked by the native check and by the code generator: the receiver is a plain `Option` or `Result` that native code holds.
- `lowering/expr/unwrap_or.rs` lowers it. The fallback is evaluated before the receiver is looked at, as the interpreter evaluates a method's arguments before the method runs, so a fallback that calls something calls it on both tiers alike.
- Three layouts are read: an `Option` of a counted value (the value, or nothing), any other `Option` (a box, or nothing), and a `Result` (a box with a tag).
- Whichever of the receiver and the fallback becomes the answer is given a reference when it was a name; whichever does not is released when it was a value made for the call.

## Decisions

- **Lowered directly, not rewritten to a `match`.** A `match` evaluates only the arm it takes, so a rewrite would skip a fallback the interpreter evaluates. The difference shows when the fallback has an effect or fails.
- **Refused, by name, as before:** `unwrap_or` on an `Option` or `Result` that carries sources or is untrusted (`Grounded<Option<T>>`, `Tainted<...>`). The grounded `Option` has its own list of what is built; this does not add to it.
- **Not allowed inside a `match` arm's body yet.** The arm check lists the methods it allows and this is not added, because no test here runs one there. It is refused by name.

## What was tested and what was not

Tested, each program on the interpreter and as a built binary with the allocation count checked (`crates/corvid-codegen-cl/tests/parity/unwrap_or.rs`); four failed before the change with the refusal:
- a map lookup found and missing, with a list fallback;
- the receiver and the fallback each as a name used again and as a value made for the call, `Some` and `None`;
- an `Option` of a number;
- a `Result`, `Ok` and `Err`, of text and of a number (`parse_int`);
- the loop `std/ui.cor` has: keys, a lookup with an empty-list fallback, numbers read from text.

The same five pass with `CORVID_DUP_DROP_PASS=0`, run by hand. A test in `native_ability.rs` holds that the check accepts it.

Not tested:
- `std:ui` itself building. It needs this, the `.join` change and the function values slice together; none is on main yet. When all three are, building it is the proof, and anything else it is refused for is the next item.
- An `Option` of an `Option`, of a `Float` or of a `Bool`: they share the boxed layout with the number that is tested.
- A fallback that fails or has an effect: the order is by construction, not held by a test.
