# A list method's loop writes into its own copy

Status: proposed 2026-12-19. Next step of the backend and AI roadmap item "The loop the compiler writes for a list method is slower than the integer helpers".

## Where it stands

```corvid
doubled = numbers.map(n -> n * 2)
kept = doubled.filter(n -> n % 3 == 0)
```

Native code writes `map` and `filter` as a loop (`list_transform_loop.rs`): a `for` over the list, with the lambda written in, adding each answer to a new list. A native `for` over a list runs over a snapshot it takes first (`corvid_list_snapshot` in `lower_for`), so a function that changes the list it maps sees the list as it was, as on the interpreter.

That loop takes about 1.3 times as long as the runtime's integer helpers ([read 2026-12-19](../../dev-log/2026-12-19-list-method-loop-machine-code-read.md)). About 10 of its 25 instructions per item add to the new list: its length, capacity and data pointer are reloaded and the length stored back on every item. The helpers take the same snapshot and write each answer over it in place. So the loop makes two lists where the helper makes one. Integer lists keep the helpers until the loop matches them.

## The design

The `for` that the loop is written as names its snapshot. `IrStmt::For` gains `snapshot: Option<(LocalId, String)>`. When it is set, `lower_for` binds the snapshot it already takes to that local, owned by the body's function, instead of releasing it when the loop ends. Nothing else changes for a `for` without it, which is every `for` a program writes.

With the snapshot named, the loops become:

- **`map`, when the result's element type is the list's**: `result[index] = f(item)` into the snapshot, and the snapshot is returned. No second list, no growing.
- **`filter`**: each kept item is written at `kept`, and the snapshot is cut to `kept` at the end by a new runtime call, `corvid_list_truncate`, beside `corvid_list_filter_int`, which sets the length and releases the items past it (none are left there for a list of numbers, since each kept item was moved forward).
- **`map` to another element type** (`List<Int>` to `List<String>`), **`fold`, `any`, `all`**: as today. The first builds a list of another kind of slot; the rest build no list.

A function that adds to the list it maps still sees the list as it was: it is the snapshot that is written, never the list.

### Why this, and not the other ways

- **A separate copy, then a `while` over it with an index.** Rejected: it brings back the second copy that was removed on 2026-12-17 (that alone was 15%). It also loses the `for` that a calc rule's budget counts rounds by (`writes_a_lambda_in`, `rule_rounds`), so the budget would need a second rule.
- **A new IR form for an in-place transform.** Rejected: a second loop form, with its own ownership, failure and budget rules, where one optional field on the `for` reuses all of them (rule 7).
- **Skip the snapshot when nothing in the body can reach the list.** Measured on 2026-12-18 at about 3%, inside the spread between runs; not built.

### Ownership and failure

The named snapshot is a local like any other: `dup_drop` sees it bound by the `for` and released by its last use, the `return`. A failure inside the loop (an overflow, a function that fails) unwinds as it does now, and the snapshot is released with the loop's other locals. That is held by the existing parity tests of failures inside a list method, which must pass unchanged.

## Both tiers

Only native code writes these loops; the interpreter's `map` and `filter` do not change. Every parity test of a list method (`function_values.rs`, the list tests) runs the same program on both and compares the answer and the allocation count. With the snapshot reused, the count drops by one list for each `map` and `filter`, and the tests that hold an exact count are updated to the new number, each named in the slice's dev-log.

## Measured before it is kept

The slice is kept only if the measurement shows it: the program of the [dev-log](../../dev-log/2026-12-19-list-method-loop-machine-code-read.md), ten runs each, against the helpers. If the loop then matches the helpers within the spread between runs, a second slice retires the helpers and the integer lambda list.

## Slices

1. `For.snapshot`, the in-place `map` and `filter`, `corvid_list_truncate`, the measurement.
2. If the loop matches the helpers: retire them.

## Not covered

- Linux and x86-64 are not measured in slice 1.
- `map` to another element type keeps building a new list.

## What was built (2026-12-19)

Slice 1's `map` was built by a smaller route than the design above, after reading the ownership passes it would touch.

Naming the `for`'s snapshot makes the `for` define a second local, which every ownership pass (liveness, loop-carried values, scope reduction, pair elimination and the rest) would have to learn. Instead the loop makes the copy itself, as an ordinary local, with `list.slice(0, list.length())`, which is the same work as the snapshot (one allocation, the slots copied, one reference per item). The `for` then walks that local, and one flag on `IrStmt::For`, `walks_its_own_copy`, tells `lower_for` the list is already the loop's alone, so it takes no snapshot. The body writes `result[index] = f(item)`, which native code stores in place, and returns the copy. Every pass sees a `let`, a `for` over a local, and an index assignment, forms it already handles; only `lower_for` reads the flag. One field on the `for`, as the design said, but holding a fact and not a local.

A program's `for` always has the flag `false`. The interpreter never sees these loops.

Measured: [dev-log](../../dev-log/2026-12-19-a-list-map-writes-into-its-own-copy.md). The in-place `map` alone brings the loop level with the helpers. `filter` is next, the same way, with `corvid_list_truncate` to cut the copy to what it kept.

## Slice 2 built (2026-12-20)

The loop matched the helpers, so they are retired. A list of numbers takes the same loop as any other list. Measured in the [dev-log](../../dev-log/2026-12-20-a-list-of-numbers-takes-the-same-loop.md): 0.75 s against 0.77 s for `map`, `filter` and `fold`, and 0.43 s against 0.64 s for `any` and `all`. Retiring them brought the refusal of a failing lambda under `try` to lists of numbers, and that refusal is fixed in the same change for every list.
