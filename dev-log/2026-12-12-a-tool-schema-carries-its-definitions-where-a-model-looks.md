### A tool's schema carries its definitions where a model looks for them

**Why.** The pilot's second run (2026-12-12, Claude Sonnet 5.5, ten cents) got past the provider and failed at the task. The model read the board, then tried to move the card three times and was refused three times: it sent the column as text holding JSON, `"to": "{\"variant\":\"Done\"}"`, and the board answered `expected Column, found a string`. Its last message said the fault looked like the board's.

It was Corvid's, though not where the model thought. The tool's schema described `to` as `{"$ref": "#/components/schemas/Column"}` and carried the definition under `components/schemas`. That is where an OpenAPI document keeps its schemas. JSON Schema keeps definitions under `$defs`, and that is where a model's provider follows a reference. A reference into `components` is not followed, so the model was never shown what a `Column` is, and guessed.

**What changed.**
- *References in a tool's schema point into `$defs`*, and the definitions are carried there.
- *Only the definitions the tool reaches are carried.* Every tool used to carry every type in the application, so each tool's description grew with the application. The board's `add_card` now carries none, and `move_card` carries `Column` alone.
- *The test holds it*: a nested record is a reference into `$defs`; what that record refers to is carried too; nothing in a tool's schema refers to `components`; a tool that reaches no other type carries no definitions.

**Decisions.**
- *The contract and the OpenAPI document are unchanged.* `components/schemas` is right for them. Only what an assistant is shown moves.
- *Carried, not inlined.* A type that refers to itself cannot be written inline, and a type used in three fields would be written three times.
- *Three tiers.* The backend's one definition of a type is what the assistant's tool describes; this makes the description one a model can read.

**What this does not fix.** A choice with no data still has to be sent as an object naming its variant. A model shown the definition can do that; a person or a script writing `"Done"` is still refused. That is market readiness item 120, and it needs its proposal.

**Tested.** The assistant endpoint's tests pass with the stronger test (19 with the remote-action tests). The board's browser script, the review desk's protocol script and the scripted measure pass against the new schema.

**Not tested.** A model has not yet read the new schema. The pilot's third run is that test.
