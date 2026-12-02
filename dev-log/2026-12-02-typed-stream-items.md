### A typed stream yields every item (TS-2a)

`Stream<Issue>` says the answer is any number of issues, but a typed prompt stream asked the model for one `Issue` and yielded exactly that one. Now every typed stream is asked for `{"items": [Issue, ...]}` and yields each item, in order, held to its type.

**Now:**
- **One request shape.** `corvid_prompt_format::prompt_reply_schema` says what a prompt with a given return type is asked for. The interpreter, the local-model context check and the contract's cost bound each used to strip `Stream<...>` themselves; now all three call it. `streamed_item` decides which streams list items: every `Stream<T>` except `Stream<String>` (text) and `Stream<Partial<T>>` (snapshots of one value).
- **One decode path.** The interpreter reads the whole answer as `List<T>` through the path a typed answer takes, so repair, grounding, citations and refinements apply unchanged, then yields each item. The call's cost and tokens ride the last item. An answer of another shape is refused by name, never read as one item.
- **Every model and dispatch clause.** Routes, fallbacks and ensembles all use the same request.

**Decisions:** the [proposal](../docs/proposals/typed-prompt-streams.md) planned local models first (TS-2). No adapter streams structured output today, local or hosted, so items come from the whole answer for now. Asking every model for the list shape at once keeps one request shape across tiers. Yielding each item as it closes comes with TS-2b (local token streaming through the TS-1 reader) and TS-3 (hosted). Frontend agreed on 2026-12-02 (review brief item 16): no page relies on exactly one item.

**Proof:**
- `a_typed_stream_yields_every_item_in_order` (interpreter): three items in order, zero items, a bare item refused by name, and an item of the wrong type refused;
- `a_typed_stream_yields_every_item_of_its_type_and_replays` (local GGUF): the items the same constrained generation answers, and a replay that reads no weights;
- the interpreter's 288 tests pass.
