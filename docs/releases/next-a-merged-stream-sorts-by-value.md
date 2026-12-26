# A sorted stream sorts by value

This page is the record the next release's notes copy under "What stopped compiling" and "What was fixed". It is not a release's notes by itself.

## What stopped compiling

### `ordered_by("sorted")` on a stream of records

A program that sorts a stream of records, on one stream or on `merge(...)`, no longer compiles:

```corvid
type Reading:
    level: Int
    label: String

agent by_level(groups: List<Stream<Reading>>) -> Stream<Reading>:
    return merge(groups).ordered_by("sorted")
```

The compiler now says:

```
type mismatch in ordered_by("sorted"), which sorts only what a list can sort: expected `Stream<Int>, Stream<Float> or Stream<String>`, got `Stream<Reading>`
```

**Why.** Corvid gives a record no order: `list.sort()` has always refused a list of records. A sorted stream of records was ordered by a JSON text of each record, an order the language never defined, and it was wrong:

- For a number field, as text, `level: 10` came before `level: 9`, and `2.5` came after `10.0`.
- Even for text fields, the JSON quotes changed the order: a record whose `label` is `"a b"` came before one whose `label` is `"a"`, where text order puts `"a"` first.

A program that relied on this got its elements in the wrong order with no error. Refusing it is the fix.

**What to do.** If the order does not matter, merge with `ordered_by("fifo")` (each stream in turn, whole) or `ordered_by("fair_round_robin")` (one element from each stream in turn). If you need the records sorted by a field, collect them into a list and sort that, or sort a stream of the field's values. Sorting a stream of records by a named field is planned, not built.

**Which stability rule applies.** [What may change](../stability.md), "New refusals": when the compiler starts refusing something that was a mistake all along, that is a fix, not a breaking change, and it is listed in the release notes. The two-release warning period in "Renames and removals" is for syntax that was correct and is being renamed or removed. It does not apply here: no correct program used this, because the order it gave was wrong. The page's "What is not covered" says the same thing about behaviour that contradicts the reference. The streaming reference says `"sorted"` gives a sorted order, and this did not.

## What was fixed

### A sorted stream of numbers sorts by value

`ordered_by("sorted")` on a stream of `Int`s or `Float`s sorted by a text of each value, so `10` came before `9` and `10.0` before `2.5`. It now sorts by value, in the order `list.sort()` gives: `-1.5`, `2.5`, `9.0`, `10.0`. Text still sorts as text, by its bytes. Elements that sort equal keep the order they arrived in.

This runs on the interpreter (`corvid run`, `corvid serve`, `corvid test`). A built program refuses `merge` and `ordered_by` by name, as it did before; the native side is still to come.
