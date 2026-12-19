# `Int` and `Bool` map keys in native code

**Status.** Built 2026-12-19, both slices in one change. Proposed 2026-12-19, by the Mac session (#1047). Builds the open half of "A query's grouped stages and `nearest` are refused in native code" on the [backend and AI roadmap](../backend-ai-roadmap.md).

## What a developer meets today

```corvid
agent busiest_hours() -> Map<Int, Int>:
    return Visit.count_by(fn (v) -> v.hour)

agent open_by_flag() -> Map<Bool, Int>:
    return Ticket.count_by(fn (t) -> t.urgent)
```

Both run under `corvid run` and `corvid serve`. `corvid build` refuses both: "a `Map<Int, Int>` has `Int` keys, and a built program's map keys are `String`, `Decimal`, …". The same refusal meets any `Map<Int, V>` or `Map<Bool, V>` a program writes itself, such as a literal, a parameter, a record field or a decoded body. A dashboard's breakdowns by hour, by count or by a flag are therefore not deployable as a built server.

## Design

A native map holds its entries as pairs of slots, and its descriptor says how to compare keys (`key_kind`, an `EqualityLayout`). Today every key slot holds a counted pointer to text, which the map retains, releases and traces.

An `Int` or `Bool` key is held **in its slot as its value**, as an `Int` value already is when `owns_values` is 0. The map's `key_kind` is `EqualityLayout::Int` or `EqualityLayout::Bool`, and that kind alone says the keys are not counted. So nothing else is added to the descriptor, and no second flag can disagree with it.

| Place | What changes |
| --- | --- |
| `ordered_map.c` `find` | An unboxed key kind compares slots as integers. |
| `set`, destroy, trace | A key of an unboxed kind is never retained, released or traced. |
| Snapshot of the keys (`keys()`, iteration) | The keys are copied, not retained, into a list of `Int` or `Bool`. |
| `require_int` (compound assignment on a missing key) | Names the missing key as a number, or as `true` or `false`, in the interpreter's words. |
| `map_support::native_string_map` | Admits `Int` and `Bool` keys. The refusal's list of held kinds is read from the same rule, so it changes with it. |
| Lowering | Passes the key kind for `Int` and `Bool`. The ownership analysis already treats `Int` and `Bool` as uncounted, so a key is neither retained nor released. |
| Native value reader and builder (`typed_json`) | Read and build a map's key by the key's type, so the shared encoder and decoder give the public form both engines already agree on: an array of `[key, value]` pairs. |
| Equality of two maps | Compares keys by the map's kind, as `find` does. |
| A table's grouped stage | The refusal for `Int` and `Bool` keys goes. The answer is already decoded in the database's order (`decode_entries_in_order`). |

**Three tiers.** The backend's grouped totals become deployable. The interface gets the same JSON from both servers, because the encoder is shared. An assistant reading an action's `Map<Int, V>` answer reads one form wherever the app runs. Nothing new is exposed to an AI.

**Alternatives.**

- *Hold an `Int` key as its text*, as a `Decimal` is held, converting at the boundary. This needs no change to the map, but every read of a key would parse text, and `keys()` would have to build numbers back. It is a second representation of `Int`, which the rules ask us not to make.
- *Box an `Int` key in a counted cell.* This keeps the map's "every key is a pointer" rule, but allocates per key and adds a free per key, for no gain over holding the value.

Holding the value wins: it is what an `Int` value already is in the map, and what an `Int` is everywhere else in native code.

**Stability.** Nothing a program does under `corvid serve` or `corvid run` changes. Programs that `corvid build` refused now build. The refusal text changes for the key kinds now held.

## Slices

1. The runtime map and lowering for `Map<Int, V>` and `Map<Bool, V>` written in a program: literal, index, set, `in`, iteration, `keys()`, `values()`, compound assignment, equality, encoding and decoding. Held by a parity test that runs the same programs on the interpreter and built, comparing answers and allocation counts.
2. A table's grouped stage by an `Int` or `Bool` key. Held by `native_table_queries.rs` running `count_by` and `sum_by` by an `Int` and a `Bool` both ways, and by a built server's answer compared with `corvid serve`'s.

Out of scope: `Float` keys (the interpreter's own rules for a `Float` key come first) and record keys.
