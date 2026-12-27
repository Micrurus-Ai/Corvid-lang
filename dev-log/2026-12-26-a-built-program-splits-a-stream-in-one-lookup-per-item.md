# A built program splits a stream in one lookup per item

Readiness item 358, and a fix to #1402 found while measuring it.

## What changed

- **`corvid build` takes `split_by`, `merge` and `ordered_by`.** #1402 built the three operations in native code and held them with parity tests, which compile straight to a binary. The driver's check of what native code runs (`native_ability.rs`) was not changed with them, so `corvid build` and `corvid run --target native` still refused each one ("the stream operators run on the interpreter for now"). That was my mistake in #1402: what-works-today and the proposal said `corvid build` ran them.
  - The check now accepts the three operations, and a `for` loop over the stream a merge or an ordering makes.
  - The refusal's words now name what is still interpreter-only: resuming a stream.
- **A hash that agrees with `==`.** `equality::structural_hash` sits beside `corvid_structural_eq` and walks a value node by node as the comparison does:
  - `0.0` and `-0.0` hash alike.
  - A text-held scalar hashes by its value, through a hash written beside its own comparison (`decimal::slot_hash`, `time::time_slot_hash`, `currency::currency_or_locale_slot_hash`). Each parsed type's `Hash` agrees with its `Eq`.
  - `Bytes`, `Secret` and `Tensor` compare in constant time or by their whole contents, so they hash by kind alone.
  - A map hashes by its length, since its entries compare in any order.
  - It stops after 256 nodes. Equal values walk alike, so a prefix keeps the rule.
- **`split_by` finds a key's group by that hash.** `==` confirms the group among the few with that hash, so a `NaN` key still makes a group of its own. The seed is new for each split, so no stream can pick keys that all share one hash.

## Decisions

- **Confirm with `==`, never trust the hash alone.** A hash is allowed to be coarse: two different values may share one. Being coarse costs speed, never correctness. That is what lets `Bytes` and `Secret` keep their constant-time comparison.
- **The hash lives beside the comparison it agrees with.** One file holds both walks, and each scalar's hash sits next to its equality, so a change to one is seen beside the other.

## Tested

- New `a_program_that_fans_a_stream_out_builds` (`corvid-cli`) runs `split_by` and a fair `merge` through `corvid run`, `corvid build` plus the binary, and `corvid run --target native`, with the same output. Before the fix, `corvid build` refused it.
- New parity tests:
  - `keys_group_by_equality_whatever_their_type`: a `Decimal` key with `2.50`, `2.5` and `2.500`; a record key; an optional key with `None`, `Some("")` and `Some("x")`.
  - `a_stream_with_very_many_groups_splits_into_each`: 6,000 items in 2,000 groups.
- The other ten fan-out parity tests and the fan-out `try` test pass. `corvid-runtime` lib 1095. `corvid-driver` lib 323.
- Measured by hand on this Mac, 2026-12-26, three runs each. One built program puts 40,000 items into 40,000 groups. With the old search: 53.2, 54.7 and 54.9 s. With the hash: 0.08, 0.08 and 0.11 s. Same answer, 40,000, as `corvid run`.
- A `merge` over a held list of streams also builds and matches the interpreter (by hand).

## Not tested

- No unit test calls `structural_hash` on its own. The parity tests reach it for `Decimal`, record, `Option`, `Int`, `String` and `Float` keys. Time, currency and locale keys are covered only by reading the code.
