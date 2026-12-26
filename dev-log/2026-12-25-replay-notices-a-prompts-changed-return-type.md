# Replay notices a prompt's changed return type

Readiness item 419, found with 409 (#1319).

**What was weak.** A recorded model call (`llm_call`) held the prompt's name, model, text and arguments, but not the type its reply was asked for. A recording of `prompt classify(...) -> Category`, replayed against a program whose `classify` now returns `Priority`, served the recorded reply to the new type, and the run went on, or failed with a decoding error that did not say the type had changed. Replay is used as a regression check, and a changed contract should stop it.

**What it does now.**

- `TraceEvent::LlmCall` has an optional `output_schema` (`corvid-trace-schema/src/event.rs`): the schema the reply was asked for, or `null` for a reply in plain text. Absent means not recorded, which is every trace written before this change. A field that is present reads back even as `null` (`recorded_even_when_null`), so "plain text" and "not recorded" are told apart, and a prompt changed from `-> String` to a typed reply is noticed too.
- The runtime writes it at both places it traces a model call (`runtime/llm_dispatch.rs`, the whole call and the live stream), from the request's own `output_schema`: the schema `corvid_prompt_format::prompt_reply_schema` builds, which the adapter sends the model. No second type printer.
- Replay compares it in `llm_call_matches` (`replay/mod.rs`) when the recording holds one (`replay/reply_type.rs`). When the reply type is what differs, the divergence says so: "prompt `classify` returns `Priority`, and the trace recorded it returning `Category`: its return type changed since the recording". This holds in substitute, differential and mutation replay.
- A type with variants is named by reading back the name its schema writes, `corvid_public_json::schema::sum_type_name`, beside `variant`, which writes it. Any other type is shown as its schema, cut at 160 characters.

**Decided here.**

- The schema itself, not a fingerprint. A fingerprint is smaller but cannot say what the recorded type was, and the divergence should name both. The schema is already built for every call, and a trace already holds the full prompt text, so its size is in proportion.
- Compare the schema, not the declared type's name. The schema is what the model is asked for and what the recorded reply answered, and it is the only description of the type a built program's runtime holds: native code passes the schema text to the runtime and nothing else. Recording a type name would need a codegen and `ffi_bridge` change. So two records with the same fields under different names replay as the same, which is right: the request to the model is the same.
- No `SCHEMA_VERSION` bump. The field is optional and additive, as `sampling` and `engine` were. An absent field keeps today's behaviour, so every earlier trace replays as before (the stability rule: traces written by an earlier release are read by every later one).

**Native code.** A built program's prompt calls reach `call_llm_ref_streamed` in the runtime with the schema the compiler embedded (`codegen-cl/src/lowering/prompt.rs`, from the same `prompt_reply_schema`), and it replays through the same `ReplaySource`. So nothing in `ffi_bridge` or codegen changed. In `crates/corvid-codegen-cl/tests/replay_native.rs` the normalised trace comparison now carries `output_schema`, so it holds that a built program's record and replay write the same reply type. Two other test files there, `record_native.rs` and `replay_differential.rs`, only gained `output_schema: None` where they build an event.

## Tested

On Linux (WSL), with the fix:

- `cargo check --workspace --tests`: compiles, so every place that builds a model-call event was updated.

- `cargo test -p corvid-runtime -p corvid-trace-schema -p corvid-public-json --lib -- replay reply_type sum_type_name reply_schema`: 20 passed in corvid-runtime (the replay tests, with 2 new in `replay::reply_type::tests`: the same type, none recorded, plain text against a typed reply; and the words for a changed sum type, plain text and a record), 1 in corvid-trace-schema (new: a reply schema, a `null` and an absent field read back as written), 16 in corvid-public-json (with the new `a_sum_types_schema_names_its_type`).
- `cargo test -p corvid-trace-schema --test roundtrip`: passed, with a recorded reply schema in the round trip.
- `cargo test -p corvid-driver --test replay_notices_a_prompts_changed_return_type`: 2 passed, one on the interpreter and one as built binaries. Each records `classify -> Category`, holds that the trace records the type, replays the same program, replays a copy with the type removed (as an earlier release wrote it), and replays against the program whose `classify` returns `Priority`, which stops with the divergence naming the prompt and both types.

With the old behaviour (`reply_type::recorded` writing nothing and `reply_type::matches` always true), both driver tests and both `reply_type` unit tests failed. The driver tests failed at the first check, that the trace records the reply type, so the replay against the changed program was not reached in that run; the unit tests show the comparison and the words.

## Not tested

- The full suites of corvid-runtime, corvid-driver, corvid-cli and corvid-codegen-cl (`replay_native.rs` among them), the parity suite and `verify --corpus`: left to CI.
- A trace written by a published release's binary: the compatibility collection's traces hold no `output_schema`, which is the case the driver test builds by removing it; that collection is replayed by CI.
- Windows and macOS.
