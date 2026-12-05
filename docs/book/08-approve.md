# Approve

## What approve is

`approve` is a compile-time token. The compiler refuses to emit a
binary unless every reachable call site of a protected tool is
preceded by an `approve` of the matching shape. A tool is protected
in either of two ways:

1. **Declared**: the `dangerous` marker on the tool declaration.
2. **Derived**: the tool's effect row composes `trust:
   supervisor_required` or `trust: human_required`. High-trust
   semantics imply the approve requirement — an author who declares
   supervisor-required trust but forgets the `dangerous` marker still
   gets compile-time protection, and the diagnostic names the effect
   and tier that created the obligation.

`autonomous` (and the confidence-gated
`autonomous_if_confident(...)`, which typechecks as autonomous and
escalates at runtime) derives no requirement. The `trust:` dimension
additionally feeds `@trust(...)` constraints and runtime approval
routing.

## The shape

```corvid-fragment
approve <PascalCaseAction>(<args matching the call>)
```

By convention the action name matches the tool name in PascalCase, but
the compiler's rule is purely structural: the arguments to `approve`
must match the arguments to the protected call.

## Example

```corvid-fragment
agent main() -> String:
    approve Refund(50.0, "cust_123")
    return refund(50.0, "cust_123")
```

If you remove the `approve` line, the compiler fails:

```text
[E0101] error: dangerous tool `refund` called without a prior `approve`
    │ Help: add `approve Refund(arg1, arg2)` on the line before this call

1 error(s) found.
```

The derived form fails the same way, naming the declaration that
created the obligation:

```text
error: tool `submit_payment` composes `trust: human_required` (from
effect `payment_write`) and was called without a prior `approve` —
high-trust tools require approval exactly like `dangerous` ones
    │ Help: add `approve SubmitPayment(arg1)` on the line before this
    │ call, or lower `trust:` on effect `payment_write` if
    │ `human_required` overstates the tool's real authority requirement
```

## Lexical scope

`approve` is lexically scoped. An `approve` inside an `if` branch
authorizes only the calls in that branch. An `approve` inside a loop
authorizes only the calls in that iteration of the loop body.

```corvid-fragment
agent main() -> String:
    if needs_refund:
        approve Refund(50.0, "cust_123")
        return refund(50.0, "cust_123")     # ok
    return refund(50.0, "cust_123")          # error: no approve in scope
```

## Why lexical, not body-wide

A body-wide approve would mean "any call to this tool anywhere in the
agent body is fine," which defeats the purpose. The lexical rule means
your audit log shows exactly which control-flow path produced each
authorized call.

There is one body-wide token concept used internally
(`approval.token_lexical_only`) that lets the typechecker discriminate
between "you forgot the approve" (no approve seen anywhere in this
body) and "you put the approve in the wrong scope" (approve seen
elsewhere but not in scope here). The two diagnostics fire with
different `guarantee_id`s so you can tell at a glance which mistake
you made.

## Injection defense: untrusted content can't reach dangerous calls

Approve gates *whether* a consequential action runs. Taint gates
*what data* can parameterize one. An effect declared `data:
untrusted` marks its results as attacker-influenceable — retrieved
documents, inbound user messages, untrusted MCP output:

```corvid
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content
```

A value from such a source has type `Tainted<String>`, and taint is
CONTAGIOUS: concatenating it keeps the taint, and — the rule that
models prompt injection — a prompt that reads tainted content
produces tainted output (the LLM read attacker-controlled text, so
its answer is attacker-influenced). `Tainted<T>` is never assignable
to `T`, and passing it to an approval-requiring call (a `dangerous`
tool, or one whose trust tier is `supervisor_required` /
`human_required`) is a **compile error**:

```corvid-error
agent assistant(url: String) -> String:
    page = fetch_page(url)
    recipient = extract_recipient(page)   # Tainted<String>
    return pay(recipient, 100.0)          # error: untrusted content
                                          # cannot parameterize pay
```

The only way through is the explicit `trusted(expr)` boundary — one
greppable, reviewable place where a human asserts the value has been
constrained (a `with judged` guard scored it, a refinement forced
its shape, an allowlist checked it):

```corvid-fragment
    recipient = trusted(validate(extract_recipient(page)))
    approve Pay(recipient, 100.0)
    return pay(recipient, 100.0)
```

So prompt injection — OWASP's #1 LLM risk — is caught by the
compiler, not left to runtime hope. Taint is compile-time only:
at runtime a `Tainted<String>` is just a `String`.

### Working with untrusted values

Untrusted text is still text. A built-in method on a tainted value
runs on the value, and its result is tainted; a tainted argument
taints the result too. An untrusted `Bool` decides an ordinary branch
with no ceremony:

```corvid
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

agent label(url: String) -> String:
    page = fetch_page(url)
    title = page.trim().to_upper()      # Tainted<String>
    if title.length() > 2000:           # an untrusted Bool picks a branch
        return "long"
    return "short"
```

What untrusted content may not do is decide **whether** a dangerous
call runs. Every argument below is trusted, yet whoever writes the page
chooses whether the payment happens, so the compiler refuses it:

```corvid-error
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent assistant(url: String) -> String:
    page = fetch_page(url)
    if page.contains("urgent"):
        approve Pay("boss", 5000.0)
        return pay("boss", 5000.0)      # error: untrusted content decides
    return "done"                       # whether `pay` runs
```

The same holds after a branch that leaves early (`if
page.contains("wait"): return ...` guards everything below it), and
for an agent called from such a branch that can reach a dangerous
call. The way through is the same one boundary, on the condition:
`if trusted(page.contains("urgent")):`.

A `for` over an untrusted list follows the same rule: each item is
untrusted, and the body may not hold a dangerous call, because the
list decides how many times it runs.

A field of an untrusted record and an item read by index
(`pages[0]`, `scores["home"]`) are untrusted too. So is an item an
untrusted index or key chose: in `payees[choice]` every payee may be
trusted, but the page picked which one, so the result is untrusted until
`trusted(...)` vouches for the choice.

A `match` on an untrusted value follows it too: each part a pattern
binds is untrusted, and no arm may hold a dangerous call.

One form is narrowed for now: methods that change a list in place
(`append`, `sort`, `reverse`) are refused on an untrusted list.

## At runtime

`approve` is compile-time only. There is no runtime `approve` machinery
to bypass — the binary either carries the proof or it doesn't.

## With human approval

For workflows where a human approves a specific run (not just the code
path), use `await_approval`:

```corvid-fragment
agent main() -> String:
    await_approval RefundDecision(amount: 50.0, customer: "cust_123")
    approve Refund(50.0, "cust_123")
    return refund(50.0, "cust_123")
```

`await_approval` pauses the run, persists state, and resumes when an
operator approves through the approval product surface (Phase 39).

## Adversarial coverage

The compiler's approval rule is tested against four classes of
attempted bypass:

1. `@approve` re-export through an aliased import.
2. Effect row downgrade via type erasure.
3. Reachability laundering through a higher-order function.
4. Body-wide approval inserted via macro or codegen.

The corpus that exercises these mutations lives in
`crates/corvid-types/tests/source_bypass_corpus.rs`. Each mutation is
caught with the matching `guarantee_id`.
