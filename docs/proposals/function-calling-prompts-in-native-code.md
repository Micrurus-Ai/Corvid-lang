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

#### Decided for slice 3 (2026-12-25)

The IR's spans carry no file, and an imported module's spans point into its own file, so the hash cannot be taken after lowering from the root file alone. Three ways were weighed:

- **(a) Lowering takes each file's source** and stores the hash on what it lowers. A module's source is already kept on its `ResolvedModule`; the root file's is passed to `lower_with_modules` by the driver, which has it.
- (b) A driver pass after lowering that maps each declaration back to its module's source. It needs the same source, later, and a second walk that must find every lambda again.
- (c) A hash of a canonical IR form with spans and local ids removed. No source needed, but it is a new serializer of the whole IR that must be kept in step with every IR change. That is the instability the debug text had.

**(a) is built.** The rules:

1. **One hash function.** `corvid_ir::source_hash(text)` is SHA-256 over the text with every `\r\n` read as `\n`, so a file checked out on Windows names its jobs as on any other system. Nothing else hashes source for this.
2. **What is hashed.** For a declaration (`agent`, `fn`): the source text of the whole declaration, so its name, signature and body. For a lambda: its own text. The hash is stored on `IrAgent.source_hash` and on `IrExprKind::Lambda`'s `source_hash`, both `Option<String>`. Lowering without source (`corvid_ir::lower`, used by tools and tests) leaves them `None`.
3. **The identity is the hash alone.** The declared name is in a declaration's text already. A lambda's position is left out on purpose: a line added above a lambda must not make a job ask its model again. Two functions with the same text are the same function, and the list is positional, beside the definitions the model sees, which carry the names.
4. **Native code reads it from the names table.** Each row's JSON gains `"source"` (the hash, or `null`) and `"captures"`. The interpreter reads it from the function value: a lambda's closure carries its hash, and a declaration used as a value carries its declaration's hash.
5. **Never a guessed name.** A function with no hash, in a durable job, refuses the prompt by name: "this function has no source to name it by in a durable job". A function that captures a value refuses as before, on both engines, in the same words.
6. **Old names are a read fallback, on the interpreter.** The interpreter also gives the debug-text name it gave before. The journal opens under the new name. When the new name holds nothing and the old one holds turns, the conversation goes on under the old name to its end, reading and writing, so a resumed job never splits one conversation across two names.
7. **Native code meets an old-name job by refusing it.** A turn written under the new name carries `"named": "source"` in its payload; one written under an old name, by rule 6, does not. When native code finds nothing under the new name, but the job holds a conversation turn without that mark, it refuses: "this job was saved by an earlier release; resume it on the interpreter". The check can refuse a job whose old turns belong to another prompt. That is a refusal, never a second model call.

What the hash does not cover: a function the hashed function calls. Changing a helper's body does not rename a job that uses a caller of it, as the debug text did not either. It is filed on the readiness list.

### A repair retry continues the conversation (readiness 433, 2026-12-26)

A function-calling prompt with `with repair N` used to retry after its conversation had returned: the retry was a fresh model call with the prompt's text, the refused reply and why it was refused, and no functions. The model could not see what it had looked up, so the retry answered without the facts the first answer was built on.

```corvid
prompt triage(text: String, lookup: (String) -> String) -> String:
    with repair 1
    with judged "names when the order shipped" min 0.5
    """Triage {text}"""
```

The retry is now one more turn of the same conversation:

1. **The turns.** The refused answer goes on as the model's turn (`{"role": "assistant", "content": <reply>}`), and what refused it as the next (`{"role": "user", "content": prompt_repair_feedback(refused_by, why)}`). The words are the ones a retry's text has always carried after the refused reply ("It failed schema validation: …" or "A judge refused it: …", then "Respond again, …"), from one function in `corvid-runtime/src/prompt_repair.rs`, for both engines. The turn's own text stays the prompt's.
2. **The functions stay.** Every turn of the retry offers them. Calls made in the retry count toward the same limit of eight, and once it is spent the turn may only answer (`final_answer_only`); a call asked for after that is refused as on any turn.
3. **One loop, both engines.** `corvid_runtime::prompt_functions` gains `converse_and_keep` / `converse_again` (awaiting, the interpreter's) and `converse_blocking_and_keep` / `converse_blocking_again` (blocking, native code's). `converse` and `converse_blocking` keep their signatures and call the new ones.
4. **The journal.** The retry's turns are written under the conversation's own name. The first one written after a retry begins carries `"retry_of": <refused reply>`, so a resumed conversation knows the answer it holds was refused and goes on past it. No saved turn holds the words saying why. A job saved before this change holds its retry outside the conversation, as an ordinary model call named in the call journal by what it answers; a resumed conversation with no turns left reads it there, under that name.
5. **Replay and records.** The retry turn's arguments carry the conversation, with the feedback turn. Replay, and every record that names a model call by its arguments (a held request's), compare that turn by what it answers: the feedback's words are left out, the refused reply stays (`args_by_what_they_answer`), as a retry's text is compared.
6. **Adapters.** Chat-completions providers take the two turns as they are. Anthropic's adapter turns the user turn into a user message of one text block; the roles still alternate.

Alternatives weighed: **keep the fresh call and paste the results into its text**, which duplicates the conversation's shape in a second place, and loses the functions, so the retry still cannot look anything up again; **a new conversation with the old history copied in**, which splits one conversation across two journal names, and would count calls twice or not at all. Continuing the one conversation is the only form where the limit, the journal and the trace each have one rule.

Native code is the second half, as built: `prompt_exports.rs` keeps the conversation from its first attempt, holding the request and the functions for every attempt at a stage, and calls `converse_blocking_again` for each retry. Proof: `a_repair_retry_continues_the_conversation_on_both_engines` runs one program with a judge that refuses the first answer, on both engines, and compares the answer and every model call.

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
3. **The journal's engine-neutral name.** The new identity, reading old names on the interpreter. Proof: a durable job started on the interpreter and resumed as a built binary makes no new model call, and the other way round; a job saved under the old name resumes on the interpreter, and is refused by name in native code.

## Out of scope

- A function-calling prompt that streams, which neither engine runs.
- A function value handed to a tool, which is a different boundary.
