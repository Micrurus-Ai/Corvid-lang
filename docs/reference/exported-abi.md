# Exported ABI — `pub extern "c"` agents

> Quick reference: which Corvid agents become C-ABI entry points in a
> signed cdylib, what parameter/return shapes the v1.0 boundary
> accepts, and where the boundary's current restrictions are tracked.

## What `pub extern "c"` does

A Corvid agent declared `pub extern "c"` is exported as a C-ABI
symbol when you build a library target (`corvid build --target=cdylib`
or `--target=staticlib`). The linker writes it into the binary's
dynamic-symbol table; host code (a Rust/Go/Python binding, a
`dlopen`+`dlsym` invocation, the `corvid_call_agent` C-API) can
locate and call it directly.

Without at least one `pub extern "c"` agent in your source, the build
refuses:

```text
error: library targets (cdylib / staticlib) need at least one
       `pub extern "c"` agent — the C-ABI entry point the linker
       exports.
```

There's nothing to export, so there's no point producing the
library.

## Calling from many threads

A host may call a library from any number of threads. The library serves one call at a time: each exported agent and `corvid_call_agent` waits until no other thread is inside, then runs. The native heap is single-threaded, so calls never overlap inside it. A tool or callback the library calls may call back into the library on the same thread; that call goes straight in. Calls from other threads are not parallel today; they queue.

## When a call fails

A failure inside a library call never ends the host program. It comes back to the host, which keeps running, and the next call works.

Through `corvid_call_agent`, the failure is the call's status:

- an `approve` the approver or host refuses returns `CORVID_CALL_APPROVAL_REQUIRED`, with the approval's label and the arguments it was asked with;
- a spent `@budget` returns `CORVID_CALL_BUDGET_EXCEEDED`;
- any other failure returns `CORVID_CALL_RUNTIME_ERROR` with `{"error": "<message>"}`, the message a compiled binary would print.

Called directly through an exported agent's symbol, a call that failed returns zero bits (a null pointer for a `String`). The host reads why with `int corvid_last_failure(CorvidCallStatus* status, char** message)`. It returns 1 with the status `corvid_call_agent` would have returned and the message (release it with `corvid_free_result`), or 0 when the call did not fail. Reading the failure clears it, and each direct call starts with none recorded, so it always describes the latest call on that thread, as `errno` does.

The failures returned this way:

- **Runtime errors:**
  - integer overflow, division by zero, and a list read or write out of bounds;
  - a Float outside Int range converted to an Int;
  - a Decimal or time operation that fails;
  - a text `split` by an empty separator, or `chunks` smaller than one character;
  - a currency amount that would need rounding;
  - a tensor whose values do not fit its shape;
  - a value with no JSON form (a NaN or infinite `Float`) written with `to_json` or passed to a tool or prompt;
  - a compound assignment to a missing map key;
  - a model, tokenizer, `embed`, `speak` or `draw` call that fails, such as an input of the wrong shape.
- **Refinements:** a record built or a field set outside its `where` refinement, and a call to an agent, tool or prompt with an argument outside its parameter's refinement. The tool is then never called, and the model never asked.
- **Anywhere in the agent:** these are returned wherever they happen, including a `match` arm, a guard, a `parallel:` arm, a `parallel for` body and a lambda.
- **Startup:** the library's runtime starts on its first call. A configuration it refuses is returned by each call as `CORVID_CALL_RUNTIME_ERROR`, naming it, and once the host fixes it the next call starts the runtime. Refused configurations are a model file the library imports that is missing beside it or not the file it was built against, a model catalog that does not read, connectors without `CORVID_CONNECTOR_MODE` or `CORVID_HTTP_ALLOW`, and a `traces:` export whose collector is not set.

A library exports `corvid_library_declare`, which installs its model, `traces:` and model-file declarations. The runtime calls it before it starts; a host never needs to.

Internal errors that only a compiler bug can cause still stop the program, since going on would be unsound. The design is in [a library never takes its host down](../proposals/library-failures-return.md).

## Accepted boundary types (v1.0)

| Position | Accepted types |
|---|---|
| **Parameter** | `Int`, `Float`, `Bool`, `String`, and **any record, variant, list, option, result or map with a JSON form** (as a JSON string) |
| **Return** | `Int`, `Float`, `Bool`, `String`, `Grounded<Int>`, `Grounded<Float>`, `Grounded<Bool>`, `Grounded<String>`, `Nothing`, and **any record, variant, list, option, result or map with a JSON form** (as a JSON string) |

A struct parameter arrives at the cdylib as a **caller-owned
`const char*` JSON buffer**, and a struct return leaves as a
**Corvid-owned `const char*` JSON buffer** the caller frees via
`corvid_free_string(...)`. Both are the record's **public JSON form**,
the JSON a route takes and returns and `corvid run` prints. A field
renamed with `@json(key:)`, or by a type's `@json(case:)`, travels
under its JSON key, and an encoded record's keys are sorted. The
generated C header documents each struct boundary's schema as a block
comment, built from the same key rule, so a C caller knows the exact
shape without reading the `.cor` source.

### Struct boundary contract

When a struct parameter or return uses the JSON wire:

- **Parameter**: the C caller passes UTF-8, null-terminated JSON
  matching the schema in the generated `.h`. The cdylib's wrapper
  decodes it strictly, as the schema's `additionalProperties: false`
  says. If the JSON is malformed, misses a required field or carries an
  unknown key, the wrapper **traps** the process. The C
  caller is responsible for sending well-formed JSON; richer
  error-out-parameter wiring is filed for a follow-up FFI slice.
- **Return**: the cdylib serializes the struct to UTF-8 JSON and
  hands the C caller a pointer to a Corvid-owned buffer. Free it
  via `corvid_free_string(...)`.

### What's still NOT accepted at v1.0

- **Types with no JSON form**: a `Secret`, a stream, a handle, an
  upload. The checker refuses them with the rule `from_json` and
  `to_json` use, and names the type.
- **Tool calls inside the exported agent's body**. Allowed, but
  the host must supply the tool implementation at runtime via
  the `corvid_register_tool` C-API (the same dispatch path
  `corvid serve --with-tools-cdylib` uses). The cdylib itself
  doesn't carry tool implementations.

## Worked example — scalar boundary

<!-- corvid-context classify-score
agent classify_score(applicant_id: String, balance: Float) -> Float:
    return balance
-->

```corvid in classify-score
@budget($0.50)
@trust(human_required)
pub extern "c"
agent estimate_credit_score(applicant_id: String, balance: Float) -> Float:
    approve EstimateCreditScore(applicant_id, balance)
    return classify_score(applicant_id, balance)
```

This agent:

- Takes two scalar parameters (`String`, `Float`).
- Returns a scalar (`Float`).
- Declares an `@budget` cap (signable under
  `budget.compile_time_ceiling`) and an `@trust` constraint
  (signable under `trust.constraint_enforcement` per slice
  33Q3).
- Has an `approve` boundary (signable under
  `approval.dangerous_call_requires_token`).

`corvid build --target=cdylib --sign <key>` accepts it and emits a
DSSE-signed descriptor whose `claim_guarantees` array carries the
three guarantee ids above. `corvid claim --explain <output.so>`
enumerates them as the binary's enforced surface.

## Worked example — struct boundary (33Q8)

```corvid
type Ticket:
    id: String
    amount: Int

type Receipt:
    ok: Bool
    note: String

@budget($0.20)
pub extern "c"
agent finalize_ticket(ticket: Ticket @borrowed) -> Receipt:
    return Receipt(true, ticket.id)
```

`corvid build --target=cdylib` produces a library exporting:

```c
// agent finalize_ticket(ticket: struct) -> struct
// JSON shape for parameter `ticket`:
//   {
//     "type": "object",
//     "properties": { "id": {"type": "string"}, "amount": {"type": "integer"} },
//     "required": ["id", "amount"],
//     "additionalProperties": false
//   }
// JSON shape for return value `return`:
//   {
//     "type": "object",
//     "properties": { "ok": {"type": "boolean"}, "note": {"type": "string"} },
//     "required": ["ok", "note"],
//     "additionalProperties": false
//   }
const char* finalize_ticket(const char* ticket, uint64_t* out_observation_handle);
```

The C caller passes a JSON string matching the parameter schema and
receives a JSON string matching the return schema. Both buffers are
UTF-8 + null-terminated; the return must be freed via
`corvid_free_string(...)`.

## Related references

- [`cli.md`](./cli.md) — full `corvid build` command surface.
- [`core-semantics.md`](./core-semantics.md) — the full
  guarantee registry, including the three ids the worked example
  above signs against.
- [`inventions.md`](./inventions.md) — Phase 20n-C "native
  struct returns" entry, the internal codegen work this slice
  builds on.
- ROADMAP slice **33Q8** — the closed slice that shipped the
  struct boundary.
