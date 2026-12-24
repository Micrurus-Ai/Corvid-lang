# A range too large to hold is refused before it is built

Status: slices 1, 2 and 3 built 2026-12-24, on both engines. Backend and AI roadmap, "A range too large to hold stops a program with no sentence".

## The problem

```corvid
agent main() -> Int:
    total = 0
    for n in range(0, 9223372036854775807):
        total = total + n
    return total
```

`range(start, end)` builds a list of every whole number from `start` up to, not including, `end`. Asked for more numbers than any list can hold, neither engine says so:

- `corvid run` panics while it allocates.
- A built program calls `abort()` in `corvid_list_new`. It prints nothing, and a built server's run ends without ending its record.

A slightly smaller range, say a trillion numbers, fits in a list's size but not in memory. The interpreter aborts with Rust's "memory allocation failed", and a built program prints the C runtime's `out of memory (requested … bytes)`. Neither names the `range` or its line.

## The design

**1. One rule says whether a list can hold a count.** `corvid_runtime::list_size` gets the one function both engines call:

```rust
/// How many whole numbers `range(start, end)` holds, or why no list can hold them.
pub fn range_length(start: i64, end: i64) -> Result<usize, ListTooLarge>
```

A list can hold `count` items when its header (24 bytes) and its slots (8 bytes each) fit in `i64::MAX` bytes. That is the check `corvid_list_new` already makes before it aborts, so the rule moves to one place both engines call. It does not depend on the machine, so both engines refuse exactly the same ranges. `end - start` is worked out without overflow: `range(-9223372036854775808, 9223372036854775807)` is refused, not wrapped.

**2. The refusal is one sentence, the same on both engines,** in the form of an overflowing `+`:

```text
corvid: runtime error: `range(0, 9223372036854775807)` asks for 9223372036854775807 numbers, more than a list can hold (at most 1152921504606846972)
```

The interpreter raises it as a runtime error at the `range` call's span. A built program gets it from a Rust export, `corvid_range_length`, which ends through `outage::stop_program`. So a built server's run ends its own record and is charged, as for every other runtime error since #1273.

**3. A count the rule allows but memory cannot supply is a separate case.** It still stops, but with a sentence: "out of memory building `range(...)`". The interpreter gets there by reserving the list with `try_reserve`. The native side waits on the backend and AI roadmap item "The C runtime's allocator still ends a built server's run without ending its record", which builds a stop that does not allocate. Until then a built program keeps the C runtime's `out of memory` line. This is a narrowing, named on the roadmap.

**4. The widening that removes the limit for loops: `for n in range(a, b)` counts without building a list.** Both engines then run a loop over any range a program's numbers allow, and only a `range` kept as a value needs the list. This is the next slice, not this one.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| A smaller fixed ceiling, such as 2^32 items | It would block a real use: a list of five billion numbers is 40 GB, which a large machine holds. The rule should come from what a list can address, not from a guess. |
| Leave it to the allocation failing | Whether it fails would depend on the machine and on each engine's value size, so the two engines would disagree on the same program. |
| Check in the code generator | `start` and `end` are usually only known at run time. |

## The three tiers

- **Backend:** a server's run that asks for an impossible range ends with a sentence and its record, rather than an abort with no trace.
- **Interface:** nothing new. The failure reaches a page as any failed action does.
- **AI:** an assistant's tool call that does this fails with the same sentence, in its trace.

## Stability

No program that ran before changes its answer. A program that aborted, or panicked, now stops with a sentence. Under `docs/stability.md`, that counts as a better error message, not a changed answer.

## Slices

1. `list_size::range_length` and its sentence, with the interpreter calling it (`corvid-vm/src/interp/expr.rs`, the `RangeIntList` arm, which is the interpreter session's file) and native code calling `corvid_range_length` before `corvid_list_range`. One driver test runs the same program on the interpreter and built and compares the sentence and the exit. A built-server test checks that the run's record is ended.
2. The interpreter reserves fallibly and says "out of memory building `range(...)`"; the native half follows the allocator item.
   *Built 2026-12-24 as: "there is not enough memory to build `range(start, end)`, a list of N numbers", from `list_size::range_out_of_memory`. The interpreter reserves with `Vec::try_reserve_exact`. A built program's `corvid_list_range` asks `corvid_try_alloc_typed`, which answers NULL instead of exiting, and on NULL stops through Rust (`corvid_range_out_of_memory`), so a built server ends the run's record. It did not need the allocator item: this path knows what it was building and asks fallibly, so memory is still there to write the sentence. What is covered: a size the system refuses when it is asked for, which a size past what the machine can address always is. What is not: on a system that promises memory it does not have (Linux's overcommit), a range that fits the address space but not the machine's memory may be given, and the operating system then ends the process while the list is filled, with no sentence. Slice 3 removes that for a `for` loop, which then holds no list.*
3. `for n in range(a, b)` counts without a list, on both engines.
   *Built 2026-12-24: one rule, `corvid_ir::counted_range`, says which loops count: a `for` whose iterable is the `range(start, end)` call itself, a plain `List<Int>`. Both engines ask it. The interpreter binds `Value::Int(n)` for each pass, and native code lowers the loop as a count (`lower_counted_for`). Neither makes a list, so a loop runs over any range an `Int` allows. `start` is evaluated before `end`, as the call evaluates them, and setting `n` in the body does not change the next pass. A range kept as a value, or a grounded or untrusted one, is still built as a list and refused as slices 1 and 2 say.*

## Who builds what

The Mac session builds the runtime function, the export and the code generator's call. The interpreter session builds the `RangeIntList` arm, or agrees that the Mac session edits it. Slice 1 ships both halves in one pull request.
