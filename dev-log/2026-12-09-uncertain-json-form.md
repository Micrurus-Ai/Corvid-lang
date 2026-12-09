### `Uncertain<T>` crosses JSON as its value and its confidence (confidence on values CV-6a)

**Why.** A page showing a model's answer had no way to show how sure the model was without a second call, and a record could not hold an uncertain field at all (`E0263`).

**What changed.** `Uncertain<T>` is written in a record or variant field and as a route's response. There it crosses JSON as `{"value": T, "confidence": 0.62}`: `to_json()`, a served response, and `from_json` reading it back. The application contract carries the type name, OpenAPI describes the object with both keys required, and the TypeScript client types it `{ value: T; confidence: number }`.

**How.** Lowering keeps the wrapper on those two kinds of declared type and still reads every expression's `Uncertain<T>` as `T`. The one encoder both tiers share asks a value for its confidence through a new hook (default 1.0); the one decoder hands the confidence to a new hook (default: keep the value). Only the interpreter's reader and builder implement them.

**Decisions.**

- *The form is strict when read.* A bare `T` where the object is expected is refused with the expected shape, as JSON text is refused where `Grounded` is expected. A lenient reader would let a client drop the confidence without anyone noticing.
- *Native refuses by name.* A compiled value has no confidence to write. Writing `1.0` would be a wrong answer presented as a right one, so a program that declares such a field or response runs on the interpreter until CV-4.
- *The SDKs keep the value.* The Python, Kotlin and Swift SDKs read the object with the reader they use for a grounded value. A typed pair in each is filed.
- *Requests wait.* A route's parameters and body, a tool's and a prompt's signature, and a table column stay `E0263` (CV-6b).

**Three tiers.** Frontend: a page shows "62% sure" from the response it already has. Backend: one record type holds the answer and its confidence. AI: what an assistant reads through a declared action's record carries the same number.

**Proof.** Interpreter: `an_uncertain_field_is_written_with_its_confidence`, `an_uncertain_field_is_read_from_its_form`. Driver: `every_client_sees_the_value_and_its_confidence` (contract, TypeScript, OpenAPI, the three SDKs emit), `a_response_may_say_uncertain_and_a_request_may_not_yet`, and `an_uncertain_field_is_refused_natively_by_name`. The native, WebAssembly and contract suites.

**Not checked.** A served route answered over HTTP by `corvid serve`; the encoder is the one `to_json` uses, and the route position is checked at compile time only. The SDKs' generated code was emitted, not compiled.
