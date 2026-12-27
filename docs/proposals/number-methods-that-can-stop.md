# Number methods that can stop the program, in native code

Status: built, 2026-12-20. Follows [number methods in native code](../../dev-log/2026-12-20-number-methods-in-native-code.md), which ran the methods that cannot fail.

## What is missing

Three methods stop the program on the interpreter, each with its own sentence, and `corvid build` refuses them by name:

| Call | Stops when | The interpreter says |
| --- | --- | --- |
| `n.abs()` on an `Int` | `n` is the smallest `Int` | `abs() overflows on the minimum Int` |
| `n.pow(k)` on an `Int` | `k` is negative | `pow() with a negative exponent — use to_float().pow(...) for roots` |
| `n.pow(k)` on an `Int` | the answer does not fit | `pow() overflows: 2^64 does not fit in Int` |
| `x.sqrt()` on a `Float` | `x` is negative | `sqrt() of a negative number (-4.0) — a silent NaN would poison downstream arithmetic` |

## Design

```corvid
agent area(side: Int) -> Int:
    return side.pow(2)          # stops on a side too large to square
```

1. **One place for the answer and the sentence.** `corvid_runtime::number_methods` gets `int_abs`, `int_pow` and `float_sqrt`, each returning the answer or the sentence above (`Result<_, String>`). The interpreter's arms call them and stop with `InterpErrorKind::Arithmetic(sentence)`, as they stop today. A built program calls them through `corvid_int_abs`, `corvid_int_pow` and `corvid_float_sqrt`. The sentences are written once, as the missing-key sentence is (`corvid_runtime::missing_map_key`).
2. **A built program stops as it stops on other arithmetic**: `corvid: runtime error: <sentence>, at line N`, the line given as it is for an overflowing `+` (the program's own file). The interpreter's prefix is its own (`arithmetic error: <sentence>`), as for every arithmetic stop; the sentence is the same.
3. **In a library, the failure is held, not a stop**, as `split("")` and a map's missing key are (library failures LF-3c): the export holds the sentence through `hold_runtime_error` when the call may hold, answers 0, and the test the build plan places after the statement unwinds before the answer is used. The build plan (`outage_plan`) names the three methods as ones that can fail, beside `floor` and `round`.
4. **Grounded numbers** need nothing new: a method on a grounded number lowers as the plain call and gives the answer the sources (GM-4b).

## Three tiers

- **Backend:** the same program builds and stops with the same sentence on both engines.
- **Interface:** nothing new; a server's answer to a stopped handler is unchanged.
- **AI:** nothing new; an agent calling an action that stops gets the same failure it gets today.

## Alternatives considered

- **A numbered reason, like `integer overflow` (kind 1)**, with a fixed sentence per number. Rejected: two of the sentences carry the values (`2^64`, `-4`), which a number cannot say; and the table would be a second copy of the interpreter's words.
- **A new sentence, shorter than the interpreter's.** Rejected: changing a sentence a user can see is its own decision, and the point of this slice is that both engines say the same thing. A better sentence, if one is wanted, changes the one copy.
- **Cranelift instructions for `abs` and `pow` with an overflow flag.** Rejected for `pow` (a loop of checked multiplications, written twice) and kept out for `abs` so that all three take one path.

## Slices

1. This one: the three methods on both engines, the build plan, a both-engine test of each answer and each stop, and a library test that a held stop is reported, not a crash.

Out of scope: `parse_float`, the `Option` questions, `map_err` and `range`, which are on the same roadmap line and come next.
