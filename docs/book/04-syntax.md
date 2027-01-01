# Syntax basics

Every fenced code block in this chapter marked `corvid` compiles
through the real driver in CI
(`crates/corvid-driver/tests/book_snippets_compile.rs`). Blocks
marked as **Planned** show syntax that is designed but not yet
implemented — each names the roadmap slice that ships it.

## File structure

A Corvid file is a sequence of declarations. There is no `main()`
function — the entry point is whichever `agent` you run.

```corvid-fragment
effect ...        # named effect with dimensions
tool ...          # side-effecting function (signature-only; see below)
prompt ...        # LLM-backed function
agent ...         # composable program entry
type ...          # record type
import ...        # bring in another module
```

`calc` declares a **pure function** — the body is statically
effect-free (no tools, prompts, agents, `approve`, `ask`, or
`replay`), so a calc is callable from `@deterministic` contexts
with zero ceremony and composes into every agent (compiled in CI):

```corvid
calc clamp(x: Int, lo: Int, hi: Int) -> Int:
    if x < lo:
        return lo
    elif x > hi:
        return hi
    return x

@deterministic
agent score(x: Int) -> Int:
    return clamp(x, 0, 100)
```

Calling a tool from a calc's body is a compile error naming the call;
generic `calc first<T>(...)` forms stay post-v1.0 (see
[Types](./05-types.md#generics)).

## Comments

```corvid-fragment
# single-line comment
```

> **Post-v1.0.** `#:` doc comments (rendered in `--help` and LSP
> hover) were considered and deferred: the rendering
> surface belongs with the post-v1.0 LSP-hover work, so shipping the
> token alone would be a hidden no-op. Today `#:` lexes as an
> ordinary comment.

## Identifiers and types

Identifiers are snake_case. Type names are PascalCase. Effect names are
snake_case (they look like values, not types — they ARE values).

The language keeps some words for itself, and a field, a parameter or
any other name cannot be one of them. `corvid check` names the word and
offers another name, such as `tool_name` for `tool`.

Reserved words: `agent`, `tool`, `prompt`, `eval`, `test`, `fixture`,
`mock`, `server`, `schedule`, `zone`, `type`, `session`, `identity`,
`connector`, `memory`, `import`, `as`, `pub`, `extern`, `extend`,
`public`, `package`, `try`, `on`, `error`, `retry`, `times`, `backoff`,
`linear`, `exponential`, `approve`, `dangerous`, `effect`, `uses`,
`assert`, `assert_snapshot`, `model`, `requires`, `route`,
`progressive`, `below`, `rollout`, `ensemble`, `vote`, `adversarial`,
`propose`, `challenge`, `adjudicate`, `if`, `else`, `elif`, `for`,
`while`, `in`, `return`, `yield`, `break`, `continue`, `pass`,
`replay`, `match`, `fn`, `when`, `true`, `false`, `nothing`, `and`,
`or`, `not`.

Built-in types: `Int`, `Float`, `Bool`, `String`, `Nothing`,
`List<T>`, `Stream<T>`, `Option<T>`, `Result<T,E>`, `Grounded<T>`,
`Map<K,V>`.

## Declarations

### `prompt` — LLM-backed function

```corvid
effect llm_effect:
    cost: $0.01
    latency: medium
    confidence: 0.9

prompt summarize(text: String) -> String uses llm_effect:
    "Summarize: {text}"
```

The body is a single prompt template string. Parameters interpolate
with `{param}`. The return type tells the compiler what to decode the
model output as. Decoding failure is a typed error, not a panic.

### `tool` — side-effecting function

```corvid
effect email_effect:
    cost: $0.001
    reversible: false
    trust: autonomous

tool send_email(to: String, body: String) -> Nothing uses email_effect
```

Tools are signature-only declarations: the signature carries the type
contract and the effect row; the implementation is provided by the
host through the runtime's registered-tool dispatch. Three ways to
provide one:

1. **Executing stdlib tools** — `std/io`, `std/http`, `std/db`, and
   `std/json` tools are implemented inside the runtime itself (real
   Rust: reqwest, rusqlite, serde). No host code at all.
2. **Rust FFI** — a `#[tool]`-annotated Rust function compiled into a
   signed cdylib and loaded by the runtime. An `async fn` returning
   `Result<T, E>` with `E: Display` fails by returning `Err`: Corvid
   sees a failed tool call with `E`'s message, which `try … else`
   catches on both tiers. A host tool written in C reports a failure
   by calling `corvid_tool_failed(message)` and returning null.
3. **Python host tools** — a matching function in the project's
   `tools.py`, executed via the embedded Python runtime.

In every case the effect row is enforced by the compiler at the call
site and by the runtime at dispatch — the implementation cannot
escape the declared contract.

### `agent` — composable program entry

```corvid
model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

prompt condense(text: String where len_between(1, 4000)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Condense to one sentence: {text}"

@budget($0.50)
agent main(input: String where len_between(1, 4000)) -> String:
    return condense(input)
```

Agents compose prompts and tools. They have effect rows that the
compiler infers from their bodies (you can also write them
explicitly). Agents can call other agents. Dimensional annotations
like `@budget($0.50)` bound the whole subtree of calls beneath the
agent. Here the compiler works out the worst case (at most 4,000
characters in, at most 200 tokens out, at the model's prices) and
refuses a budget below it. Where it cannot work out a worst case,
for example a prompt with no `max_tokens` on a model that declares none
either, it says why with warning
`W0252`, and the budget is held while the program runs.

### `effect` — named effect declaration

```corvid
effect refund_effect:
    cost: $50.00
    trust: supervisor_required
    reversible: false
    data: external_action
```

Effects are values you compose by name into prompts, tools, and agents
via `uses`. See **[Effects](/docs/effects)** for the full dimension
catalog.

## Control flow

Shipped today: `if`/`else`, `for … in` over lists, strings, and
streams, with `break` and `continue`, plus early `return`.

```corvid
agent count_positives(xs: List<Int>) -> Int:
    total = 0
    for x in xs:
        if x > 0:
            total = total + 1
    return total
```

`while` re-evaluates its condition before every iteration;
`break` exits the innermost loop, `continue` skips to its next
iteration, and both are compile errors outside a loop (compiled
in CI):

```corvid
agent drain(limit: Int) -> Int:
    n = 0
    total = 0
    while n < limit:
        n = n + 1
        if n % 2 == 0:
            continue
        if n > 7:
            break
        total = total + n
    return total
```

`match` gives multi-way branching over sums, `Option`, `Result`,
and literals — see [Pattern matching](./13-pattern-matching.md).

`elif` chains conditions without nesting, exactly as in Python
(compiled in CI):

```corvid
agent grade(n: Int) -> String:
    if n > 8:
        return "high"
    elif n > 5:
        return "mid"
    elif n > 2:
        return "low"
    else:
        return "none"
```

## Expressions

Strings concatenate with `+` (both sides must be `String` — see the
conversion note in **[Types](/docs/types)**). Numeric ops are
conventional (`+ - * / %`, checked). Boolean ops are `and`, `or`,
`not`. Postfix `?` on a `Result<T,E>` or `Option<T>` propagates the
error/none to the caller.

Corvid evaluates a chain of `and` or `or` operands from left to right.
An `and` chain stops at the first false value. An `or` chain stops at the
first true value. Calls and `?` expressions in the skipped operands do
not run.

For example, `divisor != 0 and total / divisor > 2` checks the divisor
before dividing. With a zero divisor, the expression returns `false`.

Join text with `+`, and turn a value that is not text into it with
`.to_string()`: `"hi " + name + ", " + count.to_string() + " books"`. A name in
braces is its value only in a prompt. Elsewhere `"hi {name}"` is those
characters, and `corvid check` warns when `name` is a name you could have
meant (`W0219`). To write such a text on purpose, split it: `"hi {" + "name}"`.
A character you cannot see or type is written by its Unicode number: `\u{a0}`
is the no-break space in `"12\u{a0}zł"`, which is how a failed test shows one.

To choose one of two values by a condition, write `a if condition else b`
(compiled in CI):

```corvid
calc shelf_label(count: Int, finished: Bool) -> String:
    state = "finished" if finished else "to read"
    books = count.to_string() + (" book" if count == 1 else " books")
    return books + ", " + state

calc share(total: Int, people: Int) -> Int:
    return 0 if people == 0 else total / people

calc size(n: Int) -> String:
    return "small" if n < 10 else "medium" if n < 100 else "large"
```

Only the chosen side runs, so `share` never divides by zero. The
condition must be a `Bool`, both sides must have one type, and `else` is
required. The `else` side may itself be chosen by a condition, as in
`size`. For more than a few cases, or to take a value apart, use `match`.
A chain like the one in `size` runs on the interpreter for now:
`corvid run` uses it and says so, and `corvid build` refuses the program
and names the line. Compiling a chain is planned.

Double-quoted strings support `\n` for newline, `\r` for carriage return,
`\t` for tab, `\\` for a backslash, `\"` for a double quote and `\0` for
a null character. In `"A\07B"`, the null character is followed by the
digit `7`. Generated Python preserves these characters.

Call methods with `value.method()`. For example, `"a,b".split(",")` returns
`["a", "b"]`, and `items.append(3)` adds an element to a list in place.
See the [function reference](../reference/functions.md) for built-in methods.

## Effect rows in signatures

```corvid
effect llm_effect:
    cost: $0.01
    latency: medium
    confidence: 0.9

effect retrieval_effect:
    cost: $0.001
    latency: low

prompt answer(question: String) -> String uses llm_effect, retrieval_effect:
    "Answer using retrieved context: {question}"
```

Effect rows are sets, not tuples. Order doesn't matter. You can union
effects across calls; the compiler computes the closure.

## Types in depth

The full formal grammar (EBNF derived from the parser) is on the
**[Grammar](/docs/grammar)** page.
[`docs/reference/lexer-rules.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/reference/lexer-rules.md)
documents the lexer's continuation rules (backslash, brackets, triple-
quoted strings).
The typing rules are in
[`docs/internals/effect-spec/03-typing-rules.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/internals/effect-spec/03-typing-rules.md).
