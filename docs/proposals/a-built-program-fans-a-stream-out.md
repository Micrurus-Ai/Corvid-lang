# A built program fans a stream out

**Status:** built 2026-12-26. Readiness item 344, the native half of stream fan-out.

## What is missing

`split_by`, `merge` and `ordered_by` run on the interpreter. A built program
refuses each by name ("human-boundary and stream combinators are
interpreter-backed in this release"). So a program that groups a stream's
items, or puts several streams into one, can't be shipped as a binary. That
breaks the rule that a feature runs on both engines.

```corvid
type Event:
    kind: String
    body: String

agent source() -> Stream<Event>:
    yield Event("bug", "crash on save")
    yield Event("feature", "dark mode")
    yield Event("bug", "slow start")

agent by_kind() -> Stream<Event>:
    groups = source().split_by("kind")
    return merge(groups).ordered_by("fair_round_robin")
```

## What the interpreter does, which the built program must match

- **`stream.split_by("field")`** reads the stream to its end. It groups the
  items by the field's value under Corvid's `==`, never by a text of the
  value, so `0.0` and `-0.0` are one group. It returns a `List<Stream<T>>`,
  one stream per group, with the groups in the order their first item
  arrived and the items in arrival order.
- **`merge(groups)`** puts a list of streams into one:
  - `fifo` (the default, and `ordered_by("fifo")` on a merge): every item of
    the first stream, then of the second, and so on;
  - `fair_round_robin`: one item from each stream that still has items, in
    turn;
  - `sorted`: every item, put in the order `list.sort()` uses (stable).
- **`stream.ordered_by(policy)`** on a stream that is not a merge: `fifo` and
  `fair_round_robin` leave it as it is; `sorted` reads it to its end and
  sorts it. The checker already refuses `sorted` on anything a list can't
  sort, so only `Int`, `Float` and `String` items get here.
- **A stream that fails while it is read** fails the whole expression, at
  that point, with the stream's own failure.

## The design

Native code already has everything this needs. Each operation is one runtime
function, and none of them adds a second copy of a rule:

| Operation | Runtime function | Rule it reuses |
| --- | --- | --- |
| `split_by` | `corvid_stream_split_by(stream, field_offset, key_layout, items_info, groups_info)` | `==` through `corvid_structural_eq`, with the equality layout code generation already emits for the field's type |
| `merge` | `corvid_stream_merge(streams, order, sort_kind, items_info, counted)` | `sorted` through the sort `list.sort()` uses (`list_sort.rs`, lifted to a function both call) |
| `ordered_by("sorted")` | `corvid_stream_sorted(stream, sort_kind, items_info, counted)` | the same sort |

`ordered_by("fifo")` and `ordered_by("fair_round_robin")` on a stream that is
not a merge compile to the stream itself, as on the interpreter.

Each function reads its source streams with the `next` a `for` loop uses
(`NativeStream::next_item`). So a streaming agent's body, a prompt's stream
and a stream this made are all read the same way, with deadlines, budgets and
held failures as a loop has them. What it returns is the list-backed stream
native code already has for a typed stream answered whole
(`Reading::WholeItems`). A group's items go into a native list of the item
type, and `split_by`'s groups into a native list of streams.

**A stream that fails while it is read.** The function lets go of every item
it had read, and of the streams it was given. It returns null with the
failure held, as a prompt call that fails does. The outage plan counts all
three operations as able to fail, so the expansion pass tests after each, and
a `try` around one catches the stream's failure as it does on the
interpreter.

**Ownership.** Each operation consumes the stream or list it is given, as the
ownership pass already reads it (`ownership.rs`). The function takes that
reference and lets it go when it has read everything.

## Alternatives considered

- **Compile the grouping and the merges as loops in generated code.** That
  needs the same logic written twice, once in code generation and once in the
  interpreter, with grouping by `==` over any field type emitted inline. The
  runtime already holds `==` and the sort order, so the runtime is where it
  belongs.
- **Pull lazily, without reading the sources to their end first.** For
  `fifo` and `fair_round_robin` that would hand the first item over sooner.
  But the interpreter reads each source to its end before the first item, and
  a lazy merge would change when a source's failure is raised, and so what a
  `try` around it sees. The first slice matches the interpreter. Lazy fan-out
  on both engines is a separate improvement, filed if it is wanted.
- **Group with a hash of the key in place of comparing it with every group.**
  `split_by` compares each item's key with one key per group, so it costs
  items × groups comparisons. The interpreter hashes the key. A native hash
  that agrees with `==` for every type does not exist yet, and writing one for
  this alone would be a second copy of equality. Comparing keeps one rule. It
  is filed as a weakness: a stream with very many groups is slow to split on
  a built program.

## The three tiers

- **Backend:** a built server runs the same fan-out its `corvid serve` does,
  so a route that groups a model's stream by a field ships as a binary.
- **Interface:** nothing changes. The page reads the same stream either way.
- **AI:** an agent that fans a prompt's typed stream out runs the same on
  both engines. A replay of a built program sees the same items in the same
  order.

## Stability

Nothing a program can depend on changes. A program the built program refused
now builds, and its answers are the interpreter's. The refusal's words go
away for these three operations only. `ask`, `choose` and stream resumption
keep it.

## Slices

- [x] One slice: the three runtime functions, the code generation that calls
  them, the outage plan, and one test that runs the same program on both
  engines and compares the groups and the order for each policy, a key of a
  `Float` with `0.0` and `-0.0`, a sorted stream of text, and a source that
  fails partway inside a `try`.

## Found while building it

- The dataflow pass read a fan-out's stream as borrowed (`dataflow/cfg.rs`),
  while the ownership pass read it as taken (`ownership.rs`). Nothing
  compiled a fan-out before, so the two never met. A stream held in a name
  was then let go twice. Both now read it as taken, held by
  `a_stream_held_in_a_name_is_taken_by_the_fan_out`.
- The expansion pass took nothing out of a fan-out to test after it, so
  counting the operations as able to fail did nothing on its own. It now
  hoists and tests each, as it does a failing call.
- A `try` around a stream whose agent writes `yield echo(x)` is refused in a
  built program, because nothing is taken out of a `yield`'s expression.
  Filed as readiness item 356, and fixed in the same pull request: the
  expansion already hoisted from a `yield`, and only the outage plan said
  it did not. Grouping by comparison is filed as 358.

The order codes the runtime reads are one table
(`corvid_runtime::merge_order::MergeOrder`), which code generation passes
from, so the two cannot disagree.

## Not in scope

- `ask`, `choose`, `resume_token` and `resume`, which keep their refusal.
- Lazy fan-out (above).
