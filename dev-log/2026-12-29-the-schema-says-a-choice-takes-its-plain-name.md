# The published schema says a choice takes its plain name

Readiness 713, found by an AI tester. A server reads a choice whose options carry no data from its option's name, `"season": "Summer"`, and has since #563. The schema it publishes did not say so. `GET /openapi.json` gave the object alone, `{"variant": "Summer"}`, for requests and answers alike, and an assistant's tool was shown the same. A client written from the schema never learned the short form; a client written by trying it sent what the schema forbids; and a generated form sent a value its own media type's schema did not allow.

Nothing a server reads or answers changes here. The description catches up.

## What it was, measured

On `corvid serve`, with a record holding a plain choice (`Season`) and a choice with an option that carries data (`Leg`):

- `components/schemas` held one entry for each type. `Season` was a `oneOf` of two objects. A request body and a reply referred to the same `Trip`.
- The server took `"Summer"`, `{"variant": "Summer"}` and the four-key object, in a route's body and an action's input, and answered each with the four-key object. A form field, a query field and a path segment took `Summer`.
- It refused `"Winter"` and `{"variant": "Winter"}` with `400`, and refused the name alone for the choice with data.
- So `"Summer"`, `season=Summer` in a form and `/seasons/Summer` were all accepted and all forbidden by the schema.

## What changed

- **`crates/corvid-public-json/src/schema.rs`:** `sum_sent` beside `sum`. `sum` is a sum type as an answer writes it, the object for each option. `sum_sent` is the same type as a request may send it: for a plain choice, the list of names first and then each object; for any other, exactly `sum`. It asks `plain_choice_names`, which a test already holds to the decoder's `is_plain_choice`, so there is no second rule for which choices are plain.
- **`crates/corvid-abi/src/openapi.rs`:** every schema writer takes which way the value travels (`Travels::Sent` or `Travels::Answered`). A path segment, a query, a request body and an action's input are sent; a reply is answered. `component_schemas` writes `<Type>.request` beside `<Type>` for each type described twice. `action_input_schema` takes the request forms, since an input is a request.
- **`crates/corvid-abi/src/openapi/request_forms.rs` (new):** which types are described twice. A type's own two descriptions are compared as written, and the difference is carried to every type that mentions one, through any wrapper. The walk is one pass over the types and their fields.
- **`crates/corvid-abi/src/assistant_tools.rs`:** a tool's input is all sent, so it carries each type once, as a request sends it, under the type's own name in `$defs`.

## Decisions

**Two descriptions, not one that allows both.** One `oneOf` with the name and the objects, used by requests and answers, is shorter. But the schema of an answer would then say an answer may be the name, which no server writes. A published schema is a claim. So a request's schema says what is read, an answer's says what is written, and where they differ there are two.

**How far the split goes.** OpenAPI names a type once and a record refers to its fields by name, so a record holding a plain choice needs two entries as well. A type that holds none has one. In the test program `Season`, `Trip` and `Booked` (which holds a `Trip`) are described twice, and `Leg` and `Stop` once. The split follows what a type holds, not whether a request sends it, so `Booked.request` is published though no request refers to it.

**The name `Trip.request`.** A Corvid type's name holds no `.`, so it cannot collide with a declared type, which `TripRequest` could. OpenAPI allows it. The answer keeps the plain name because its content is what was published before, so nothing that read `Trip` reads anything different.

**`readOnly` and `writeOnly` were considered** and do not fit: they mark a property, not one alternative of a `oneOf`.

The proposal has the full reasoning: `docs/proposals/a-plain-choice-is-its-name-in-json.md`, "What the published schema says".

## The generated clients

Read only, and unchanged. Their types for a choice come from the contract's types (`ContractType`), not from the OpenAPI document. The Python client reads the document for one thing, whether a route's request is `multipart/form-data`, which this does not touch. Their tests passed unchanged (below).

## Stability

`docs/stability.md`, "Commands and flags": output meant for programs keeps its field names, and fields may be added. Every entry under `components/schemas` keeps its name and content, and entries are added. One value changes: the `$ref` of a request that takes a type holding a plain choice now ends in `.request`. The release note says so (`docs/releases/next-the-schema-says-a-choice-takes-its-plain-name.md`).

## Found, and not fixed here

Each is reported for the readiness list.

- The description of a choice's object does not forbid a key the reader refuses. `{"variant": "Summer", "note": 1}` passes the schema and is refused with `400`. The schema-and-decoder test holds these one way only, and says so.
- The schema for a query or a form lists the object after the name. Text cannot carry an object, so only the name can be sent there.
- An answer's description marks `tag`, `type` and an empty `fields` as optional, though every answer writes all four.
- Three tests each carry a small JSON Schema checker of their own (`serve_public_json.rs`, `connector_contract_sync.rs`, and now `decode/schema_agrees.rs`).

## Tested

All in WSL on Linux, debug build, on this branch.

Seen failing first, with `sum_sent` made to return what `sum` returns (the description as it was):

- `decode::schema_agrees::a_request_may_send_exactly_what_the_reader_takes` failed on `"Spring"`: read by the decoder, forbidden by the schema. `a_plain_choices_name_is_the_first_form_a_request_is_told` failed. `an_answer_is_described_as_the_object_the_encoder_writes` passed, as it should: the answer's description was already right.
- `assistant_tools::tests::a_tool_carries_a_type_as_a_request_sends_it_under_its_own_name` failed.
- `serve_actions::every_offered_tool_has_an_object_schema_at_its_top_level` failed on its new line: the tool's first form for `Column` was an object, not the names.
- The two new tests in `openapi.rs` did not reach their assertions in that run (my test program used a reserved word, `when`, as a field's name, then lacked `traces: none`, then its types were not `public`). They were not seen failing for the right reason. `serve_public_json::a_choice_is_sent_as_the_schema_says_and_answered_as_the_schema_says` did not run in that run, because cargo stopped at the first failing test binary. What it holds was seen by hand in the same run instead: the probe above, where the schema forbade `"Summer"` and the server took it.

Passing, with the change:

- `cargo test -p corvid-public-json --lib`: `test result: ok. 116 passed; 0 failed`.
- `cargo test -p corvid-abi --lib`: `test result: ok. 152 passed; 0 failed`.
- `cargo test -p corvid-abi` integration tests, which include the generated clients' (`compiled_sdk_round_trip` 6 passed, `python_sdk_round_trip` 3 passed, `generated_python_passes_type_checkers` 4 passed, `sdk_refusals` 4 passed, `contract_forms` 3 passed): every result line `ok`, with no test changed.
- `cargo test -p corvid-cli --test serve_public_json --test serve_actions`: `6 passed; 0 failed` and `25 passed; 0 failed`.
- `cargo test -p corvid-cli --test a_built_server_serves_its_openapi_document`: `1 passed; 0 failed`. It builds a server and compares its `/openapi.json` with `corvid serve`'s for a program that now has a plain choice, a choice with data and an action.
- `cargo test -p corvid-driver --test connector_contract_sync --test book_snippets_compile`: `2 passed` and `7 passed`.
- `cargo check --workspace --tests`: finished, with the one warning `main` already has (`standard_tools` is never used).
- By hand on `corvid serve` after the change: `components/schemas` holds `Season`, `Season.request`, `Trip`, `Trip.request`; `POST /trips` takes `Trip.request` and answers `Trip`; the path segment and the action's `season` refer to `Season.request`.

## Not tested

- A built server was not sent the name, the object or a refused value by hand. That a built server reads what `corvid serve` reads is held by other tests; here only its document was compared.
- The assistant's tool list on a built server was not read. It is made by the same function from the same contract (`assistant_tools::offered`).
- The rest of `corvid-cli`'s, `corvid-driver`'s and `corvid-vm`'s tests did not run locally. CI runs them, with the `full-ci` label.
- No OpenAPI tool from outside (a client generator, Swagger UI) was run against a document with `Trip.request` in it.
- Windows and macOS: not run locally.
