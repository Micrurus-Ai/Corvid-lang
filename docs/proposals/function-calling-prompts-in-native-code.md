# Function-calling prompts in native code

**Status:** proposed 2026-12-25 by Mac, for readiness item 437. The interpreter's side of slice 1 sits in Desktop's area, so it waits for Desktop's answer before it is built.

## The problem

A prompt may take a function that the model is allowed to call:

```corvid
type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock) -> String:
    """Answer {question}. Call look_up with a product code when you need its stock."""

agent main() -> String:
    return answer_shopper("Is the blue mug in stock?", stock_of)
```

`corvid run` and `corvid serve` run this as a conversation:

1. The model is told about `look_up` and its parameters.
2. It may ask for one or more calls.
3. Each call runs and its result goes back to the model.
4. The conversation continues until the model answers in text, with at most `MAX_PROMPT_TOOL_CALLS` (8) calls.

In a durable job, the conversation keeps its own journal, so a resumed job asks nothing twice.

`corvid build` refuses the program. Native code has no JSON form for a function value (`codegen-cl/src/lowering/prompt.rs`), and the native prompt call never opens a turn in which the model can call a function. So any program that uses one runs on the interpreter only, and a built server cannot serve it. That breaks rule 21.

## What is there today

Read on 2026-12-25.

- **The conversation loop is in the interpreter**, in `corvid-vm/src/interp/prompt/tools.rs` (`call_with_functions`), with its journal in `prompt/journal.rs` (`ConversationJournal`). It holds every rule of the conversation:
  - the definitions sent to the model;
  - one id per call, never repeated;
  - the eight-call limit, and the final turn that may only answer;
  - charging each turn's cost;
  - the journal's identity, replay and commit;
  - each refusal's wording.
- **The request side is shared already.** `ToolTurn` (definitions and history) is in `corvid-runtime/src/llm`, and every adapter reads it.
- **A native typed prompt decodes the model's JSON in the runtime,** driven by a plan the compiler writes (`corvid_prompt_call_typed`'s `plan` and `typeinfos`). It encodes its arguments with code the compiler emits (`public_json`).
- **A native function value** is a counted object called with itself first and its arguments in their own machine types (see [function values in native code](function-values-in-native-code.md)).

## The design

### One conversation loop, in the runtime

The loop moves from corvid-vm to `corvid-runtime`, as `prompt_functions::converse`. It moves without a change in behaviour. Both engines call it. It asks its caller for one thing only, through a trait:

```rust
pub trait PromptFunctions {
    /// Each function the model may call: its name and its JSON Schema.
    fn definitions(&self) -> Vec<serde_json::Value>;
    /// Run `name` with the model's arguments. The result is the text the
    /// model reads, or a refusal, worded once, here.
    async fn call(&mut self, name: &str, arguments: &Map<String, Value>) -> Result<String, String>;
    /// What names these functions in a durable job's journal.
    fn identity(&self) -> serde_json::Value;
}
```

Everything else is the runtime's, written once: ids, the limit, the final-answer turn, cost, the journal (`ConversationJournal` moves with the loop), `with batch` turns, and refusals.

- **The interpreter implements `call`** with what it does today: `from_model_json` for each argument, `apply_closure`, then `to_model_text`.
- **Native code implements `call`** with an adapter the compiler writes for each function parameter of a prompt:

```text
adapter(function_value, slots: *const i64, failed: *mut i64) -> CorvidString
```

The runtime decodes each argument the model sent with the parameter's decode plan, which is the plan a typed prompt's reply already uses, into `slots`, in declaration order. The adapter then:

1. loads each argument from `slots` in its machine type;
2. calls the function value under the rule function values already follow (each argument is given, the function value is lent);
3. encodes the result as the model's text with the `public_json` encoder that native prompt arguments use;
4. returns that text.

A failure inside the function sets `failed`, and the runtime reads it as the interpreter reads an error from `apply_closure`.

So the model's arguments are read by the decoder a typed reply uses, and the result is written by the encoder a prompt's arguments use. There is no new decoder or encoder.

### The native call

`corvid_prompt_call_typed` gains one argument: a table with one row per function parameter. Each row holds:

- the name;
- the schema the compiler writes from the parameter's type, with the same names as `schema_for`;
- each parameter's name and decode plan;
- the adapter;
- the function value.

A prompt with no function parameters passes an empty table and runs exactly as now. The compiler stops refusing a function-typed prompt parameter when every parameter type and the result type of that function have a native JSON form. Any other function parameter is refused by name, saying which type has no native form.

### The journal's identity

Today a durable job names a conversation partly by `format!("{:?}", f.body())`, the interpreter's debug text of each function's body. Native code has no such text. It is also not a stable name: an IR change that alters nothing a program does would still change it, and a job saved under the old name would ask the model again.

The identity becomes engine-neutral: each function's declared name, or the source span of a lambda, plus a hash of that declaration's source text. Both engines can compute it from what the compiler already knows. This is a change to what a saved journal is called, so [the stability promise](../stability.md) applies. A job saved by an earlier release is still read: the runtime tries the new identity first, then the old one when the caller can give it. The interpreter can give the old one, and native code has none, so only native code meets a job it cannot resume. It refuses that job by name and does not start the conversation again.

### What stays refused

| Refused | Why |
| --- | --- |
| A function parameter whose types have no native JSON form | The same rule as any prompt argument. The message names the type. |
| A function that captures a value and runs in a durable job | The design, on both engines. A saved result cannot repeat writes to a captured value. |
| A function-calling prompt that streams, or returns anything but `String` | The interpreter refuses it ("a function-calling prompt must return String"). Native code refuses it with the same sentence. |

## Alternatives

- **A second loop in the runtime's FFI for native code.** It would be quicker to write, but every rule of the conversation (ids, the limit, journal names, refusal wording) would be held twice. Rejected by the single-source rule; `corvid serve`'s copy of the media-type map is the precedent.
- **Native code calls back through JSON only.** The runtime would hand the adapter the raw argument JSON, and the compiler would emit a decoder per function. That is a second JSON decoder beside the plan decoder that typed replies use. Rejected for the same reason.
- **Keep refusing, and say so.** Rejected: a program that lets a model call its functions is central to building an AI application in Corvid, and it must build.

## Three tiers

- **Backend:** one loop decides how a conversation with functions runs, on both engines and so on both servers.
- **Interface:** nothing changes for a page. A built server now serves a route whose prompt calls functions, so a page backed by one can be built.
- **AI:** the model sees the same definitions and results on both engines. An assistant calling a declared action that runs such a prompt gets the same answer from either server.

## Slices

1. **Lift the loop.** `converse`, `PromptFunctions` and `ConversationJournal` move to `corvid-runtime`. The interpreter calls them. No behaviour changes, and the interpreter's tests for function-calling prompts and their journal still pass. The journal's identity stays as it is in this slice. *The interpreter's side is Desktop's area: Mac asks first, and builds it only on Desktop's answer.*
2. **Native code runs it.** The table argument, the adapters, the compiler's schema, and the refusal for a type with no native form. Proof: one test runs the program above, and one with a record argument and two functions, on the interpreter and as a built binary, against the same scripted model replies. It compares the answer, the trace's calls and the refusals: an unknown function, a repeated id, and nine calls.
3. **The journal's engine-neutral name.** The new identity, reading old names on the interpreter. Proof: a durable job resumed on each engine makes no new model call, and a job saved under the old name resumes on the interpreter.

## Out of scope

- A function-calling prompt that streams, which neither engine runs.
- A function value handed to a tool, which is a different boundary.
