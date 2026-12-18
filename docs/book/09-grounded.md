# Grounded

Every `corvid`-tagged block compiles through the real driver in CI;
the deliberately-failing block is pinned to keep failing.

## What `Grounded<T>` is

`Grounded<T>` is a type that wraps a value with provenance. A value of
type `Grounded<String>` is not the same type as `String` — and the
compiler enforces the boundary asymmetrically, in the direction that
matters for safety:

- **Ungrounded → grounded slot: always a compile error.** You cannot
  pass a plain `String` where `Grounded<String>` is expected. A model
  output can never masquerade as sourced data.
- **Grounded → ungrounded slot: permitted by default** (the "legacy
  coercion" — the wrapper drops silently, and the typechecker records
  the site). Mark the agent `@grounded_pure` and every such site
  becomes a compile error.

This is how Corvid prevents "the model said X, and we treated X as
fact": sourced data is a different type, and strict agents refuse to
launder it away.

A record named `GroundedNote` is an ordinary record. Write `Grounded<GroundedNote>` when a note must carry source information.

## How you produce a grounded value

A tool whose effect carries `data: grounded` returns `Grounded<T>` —
the runtime attaches the provenance (source, timestamp, content hash)
when the host's retrieval implementation returns:

```corvid
effect retrieval:
    data: grounded

tool fetch_policy(path: String) -> Grounded<String> uses retrieval
```

## Grounded values flow through prompts

A prompt can take and return grounded values; `{param}` interpolation
works on them, and `cites <param> strictly` requires the model's
answer to carry text evidence from that source:

```corvid
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02
    latency: medium
    confidence: 0.9

tool fetch_policy(path: String) -> Grounded<String> uses retrieval

prompt answer(ctx: Grounded<String>) -> Grounded<String> uses llm_call:
    cites ctx strictly
    "Answer from the policy: {ctx}"

agent cited(path: String) -> Grounded<String>:
    return answer(fetch_policy(path))
```

## Lists of grounded values

The usual retrieval program reads several documents, summarises each, and
answers from all the summaries. Provenance follows through the list:

```corvid
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02

tool retrieve(query: String) -> List<Grounded<String>> uses retrieval

prompt summarise(doc: Grounded<String>) -> Grounded<String> uses llm_call:
    cites doc strictly
    "Summarise: {doc}"

prompt answer(question: String, notes: List<Grounded<String>>) -> Grounded<String> uses llm_call:
    cites notes strictly
    "Answer {question} from these notes: {notes}"

agent ask(question: String) -> Grounded<String>:
    docs = retrieve(question)
    notes: List<Grounded<String>> = []
    for doc in docs:
        notes = notes + [summarise(doc)]
    return answer(question, notes)
```

- A value that holds grounded values, such as a `List<Grounded<String>>`,
  is grounded by them: the answer's sources are every one of them.
- `cites notes strictly` checks that the answer references at least one
  of the notes. An answer that references none is refused and never
  reaches the program. That is a model that could not answer, so
  `try answer(question, notes) else ...` answers it and `try ... retry`
  asks again; with no `try`, the run stops with "citation verification
  failed". A compiled program (`corvid build`) stops at a failed check
  for now; catching it there is planned.
- A prompt can return separately grounded items, `List<Grounded<String>>`,
  each carrying the prompt's sources.
- An empty list has no sources. If retrieval finds nothing, the call to
  `answer` fails by name ("has no grounded input to cite") instead of
  answering with a `Grounded` value that has no sources. To answer anyway,
  check `docs.length()` first and answer through an ungrounded prompt.

## Fields of a grounded record

A field read from a grounded record is grounded by the record's sources.
If `doc` is a `Grounded<Doc>`, then `doc.title` is a `Grounded<String>`
carrying `doc`'s sources, so a prompt can cite the title strictly and the
sources reach the answer:

```corvid
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02

type Doc:
    title: String
    pages: Int

tool fetch(id: String) -> Grounded<Doc> uses retrieval

prompt describe(title: Grounded<String>) -> Grounded<String> uses llm_call:
    cites title strictly
    "Describe the document titled {title}"

agent about(id: String) -> Grounded<String>:
    doc = fetch(id)
    return describe(doc.title)
```

In ordinary code a grounded field reads as a plain value, as any
`Grounded<T>` does, so `log(doc.title)` simply works. An agent marked
`@grounded_pure` must keep it grounded or drop the sources explicitly.

## Methods on a grounded value

A built-in method called on a grounded value is the method on the value
inside, and its result is grounded by the same sources, as an operator's
is. So retrieved text can be trimmed, cut or searched and still be cited:

```corvid
effect retrieval:
    data: grounded

type Doc:
    title: String
    pages: Int

tool fetch(id: String) -> Grounded<Doc> uses retrieval

agent heading(id: String) -> Grounded<String>:
    doc = fetch(id)
    if doc.title.contains("draft"):
        return doc.title.replace("draft", "").trim()
    return doc.title.to_upper()
```

- `doc.title.to_upper()` is a `Grounded<String>`, `doc.title.length()` a
  `Grounded<Int>`, and `doc.title.contains("draft")` a `Grounded<Bool>`,
  which an `if` accepts.
- A grounded argument grounds the result too: in
  `text.replace("NAME", doc.title)` the result carries `doc`'s sources.
- `unwrap_discarding_sources()` is the one method that removes them.

Native code runs these calls too, with the sources attached to the
result, and a grounded number keeps its own sources there: `first + second`
carries both operands' sources, in order, in a binary built with
`corvid build` as it does with `corvid run`, and so does
`count.to_string()` on a `Grounded<Int>`. A record field, a list and an `Option` hold a
grounded number natively too. Native code writes a grounded value as JSON too,
in the interpreter's form. **Narrowed for now:** in native code, a grounded
number inside a map, and
`contains`, `sort` or `==` on a list or record of grounded numbers are
refused by name; such a program runs on the interpreter until the rest of
grounded methods GM-4c is built.

## Looping over a grounded list

A `for` over a grounded list gives each item the list's sources, as a
field read gives a field its record's:

```corvid
effect retrieval:
    data: grounded

tool find_tags(topic: String) -> Grounded<List<String>> uses retrieval

agent letters(topic: String) -> Grounded<Int>:
    tags = find_tags(topic)
    total = tags.length()
    for tag in tags:
        total = total + tag.length()
    return total
```

- `tag` is a `Grounded<String>`. An item that is already grounded, as in
  a `Grounded<List<Grounded<String>>>`, keeps its own sources.
- A `for` over a `Grounded<String>` gives each character the text's
  sources the same way.
- It runs the same in a binary built with `corvid build`.

An index reads the same way: `tags[0]` is a `Grounded<String>` with the
list's sources, and `counts["owl"]` on a `Grounded<Map<String, Int>>` is a
`Grounded<Option<Int>>`.

A grounded index grounds what it reads: `names[rank]` with a
`Grounded<Int>` rank carries the rank's sources, after the list's when the
list is grounded too.

**Narrowed for now:** an index into a grounded map, and a grounded index
or key, run on the interpreter only; `corvid build` refuses them by name.

## Matching a grounded value

A `match` takes a grounded value apart by what is inside it, and each
name a pattern binds is grounded by the same sources:

```corvid
effect retrieval:
    data: grounded

type Doc:
    title: String
    pages: Int

tool fetch(id: String) -> Grounded<Doc> uses retrieval

agent number_in_title(id: String) -> Grounded<Int>:
    return match fetch(id).title.parse_int():
        Ok(n) -> n
        Err(reason) -> fetch(id).pages
```

- `Ok(n)` binds `n` as a `Grounded<Int>`; a record pattern such as
  `Doc { title, .. }` binds `title` as a `Grounded<String>`.
- A name, `_` or `x @ ...` binds the whole grounded value as it is.
- Every case must still be covered.
- A `match` with one grounded arm and one plain arm is plain, which
  drops the grounded arm's sources. Ordinary code may do that; an agent
  marked `@grounded_pure` is refused it.

## What the compiler always refuses

Passing an ungrounded value into a grounded slot:

```corvid-error E0208
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02
    latency: medium
    confidence: 0.9

tool fetch_policy(path: String) -> Grounded<String> uses retrieval

prompt cite_answer(ctx: Grounded<String>) -> Grounded<String> uses llm_call:
    cites ctx strictly
    "Answer from {ctx}"

agent main() -> Grounded<String>:
    plain = "not grounded"
    return cite_answer(plain)
```

```text
[E0208] error: type mismatch in argument 1 to `cite_answer`
    │ Help: change the value to produce a `Grounded<String>`, or update the signature
```

### An operator's result is grounded only when its operands are sourced

An operator (`+`, `-`, `*`, `/`, `%` and the comparisons) gives a grounded result when every operand is grounded or is a literal written in the program:

```corvid-fragment
"Found: " + result          # grounded: the literal is the program's own text
result + other_result       # grounded, when both are
count + 1                   # grounded
result + note               # String: `note` has no source
price * quantity            # Int, unless `quantity` is grounded too
```

A value from outside the program's text (a model's answer with no source, a parameter, a file) cannot enter a grounded value through an operator. Where one meets a grounded operand, the result is plain, and returning it as `Grounded<T>` is an error that points at the operand with no source:

```text
[E0267] error: this value has no source, so the result is not the `Grounded<String>` this returns
```

In an `@grounded_pure` agent the operator itself is refused, because the grounded operand's sources would end there. To keep the result grounded, give the other operand a source, or return the grounded value on its own and add the words where it is shown. Text built with `"{result} and {note}"` is a plain `String` in the same way.

A built-in method follows the same rule. Its result is grounded when its receiver or an argument is, and every other argument that goes into the result is grounded or written in the program:

```corvid-fragment
result.replace("draft", "final")   # grounded: both arguments are the program's own text
result.replace("draft", note)      # String: `note` goes into the result and has no source
result.substring(0, n)             # grounded: `0` and `n` only choose which part
results.join(", ")                 # grounded
results.join(note)                 # String
results.filter(r -> r.length() > n) # grounded: the test only chooses
```

An argument goes into the result when it can become part of it: text added to text, an item added to a list, the function `map` applies. An argument that only chooses (a position, a length, a key, a test) never makes the result plain.

A name for a literal counts too. With a grounded `doc`, both results below keep the same sources as writing the literals in place.

```corvid
agent title(doc: Grounded<String>) -> Grounded<String>:
    head = "Summary: "
    return head + doc

agent edited(doc: Grounded<String>) -> Grounded<String>:
    suffix = "days."
    return doc.replace("days", suffix)
```

Bind the name once outside branches and loops. A second assignment anywhere in the body, even later or in just one branch, rules it out. Updating one item of a list counts as a write to the list. A parameter or a plain answer from a model cannot supply a constant this way.

When both operands are grounded, the result records the left and right operand chains in that order and uses the lower of their confidence scores. A literal contributes an empty chain and a confidence of 1.

When a host calls `corvid_grounded_sources` on a handle with derived provenance, it receives retrieval names from the operands in left-to-right order. For example, if the left operand came from `catalog` and the right came from both `catalog` and `inventory`, the result lists `catalog` and `inventory` once each.

A native host that needs to query a heap string's sources later must capture its grounded handle while it still owns a live reference to the string. The captured handle survives the string's release. Call `corvid_grounded_release` when you finish querying it.

A helper can take a sourced value and return a new one. The checker follows the parameter through assignments and requires a source on each reachable return path.

```corvid
agent add_suffix(value: Grounded<String>) -> Grounded<String>:
    return value + "!"
```

Command-line arguments arrive as plain data. Give a command-line entry agent a plain parameter and obtain its sourced value through a retrieval tool. A Rust host invoking the interpreter can pass an existing `Value::Grounded` to a `Grounded<T>` parameter. Passing an ordinary string there produces a type mismatch.

## Strict mode: `@grounded_pure`

By default, passing a `Grounded<String>` into a plain `String` slot
coerces silently (the legacy rule). Mark the agent `@grounded_pure`
and the compiler refuses every laundering shape:

```corvid-error E0114
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02
    latency: medium
    confidence: 0.9

tool fetch_policy(path: String) -> Grounded<String> uses retrieval

prompt decide(policy: String) -> Bool uses llm_call:
    "Decide from policy: {policy}"

@grounded_pure
agent main() -> Bool:
    policy = fetch_policy("data/policy.txt")
    return decide(policy)
```

```text
error: agent `main` is marked `@grounded_pure` but silently coerces a
`Grounded<T>` into a non-grounded slot at `Grounded<String>`
    │ Help: preserve the `Grounded<T>` wrapper — return / parameter /
    │ field types should match the source's grounding, not strip it.
```

`@grounded_pure` composes through the call graph the same way
`@deterministic` does: a `@grounded_pure` agent may only call agents
that are themselves `@grounded_pure`.

## Named unwrap methods

`g.unwrap_discarding_sources()` is built: it gives the bare value and
drops its sources, and it is the one method that does. A program cannot
yet read a grounded value's sources, for example to write "from note 1"
on a page; they reach a caller as JSON.

> **Planned.** Two more named methods are designed so that every way of
> leaving `Grounded` is explicit. Reading the sources as a value is
> planned too, and has no spelling yet.

```corvid-planned
g.unwrap_with_citation()         # String including the citation marker
g.value()                        # bare T, but the trace records the unwrap
```

## Why this is the moat

In every other language, "the model said X" and "the document said X"
are the same `String`. The auditor cannot tell which one made the
decision. In Corvid they are different types: sourced data can never
be forged from model output (always enforced), and strict agents
(`@grounded_pure`) additionally refuse to drop provenance silently.
