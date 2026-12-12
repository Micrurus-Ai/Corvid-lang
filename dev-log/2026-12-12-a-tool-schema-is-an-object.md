### A tool's input schema is an object, as the protocol requires

**Why.** The first run of the measure against a real model (the pilot, 2026-12-12, Claude Sonnet 5.5, four cents) was refused in the actions arm before the model was asked anything: `tools.0.custom.input_schema.type: Field required`. The board offers `move_card(move: MoveCard)` to assistants, and Corvid described that tool's input as a bare reference: `{"$ref": "#/components/schemas/MoveCard", "components": {...}}`. The Model Context Protocol says a tool's input schema is an object schema at its top level, and the provider holds tools to that. So any action that takes one record, which is the usual shape of an action, could not be given to a model through a standard client. No test caught it, because every test of the assistant endpoint used an action that takes its inputs as separate parameters.

**What changed.**
- *An action that takes one record is offered with that record's own schema*, in place of a reference to it: `type: object`, its properties, what is required, its rules. Records and choices further down are still references, and what they refer to is carried in the schema as before.
- *A test holds every offered tool to it*: an object at the top level, never only a reference; a nested record's reference resolves inside the schema; and the action accepts what the schema describes and refuses what it forbids.

**Decisions.**
- *The record's schema is put in place, not wrapped.* The action's input is the record, so the tool's arguments are the record's fields. Wrapping it in `{move: ...}` would describe an input the action does not take.
- *Fixed where tools are listed, not in the measure.* The measure could have rewritten the schema before handing it to the model. That would have hidden a fault every other client would still meet.
- *Three tiers.* This is the assistant's tier reading the backend's one definition: the same record type checks the form, the JSON body and now, correctly described, the assistant's call.

**Found by.** The pilot. The screenshot arm of the same pilot finished its task in three steps, so the harness, the provider's computer-use tools and the cost accounting are shown to work against the real service. The actions arm made no model call. The pilot is run again once this is merged.

**Tested.** The new test fails without the fix, naming `move_card`, and passes with it; the assistant endpoint's 18 tests pass. Against a served board, all four of its tools now list an object schema.

**Not tested.** Whether the provider accepts the nested references as carried (`#/components/schemas/...` beside the schema). The pilot's second run is what tests it.
