### Native code writes the JSON form of a grounded value (grounded methods GM-4c-2)

The native JSON encoder refused every grounded value: "native code keeps no provenance for a `Grounded` value". That was true when it was written. Since GM-4a every native grounded value is a heap value whose sources the runtime keeps by its address, so the reason no longer held, and a native binary could not print, nor a native route return, a grounded value inside a record or a list.

**What changed:**
- The native reader's hook for a grounded value reads the sources by the value's address and answers the inner value: the value itself for a grounded text, record or list, and the number read out of its heap value for a grounded number. The encoder writes `{"value": ..., "sources": [...]}`, each source as `{"kind", "name", "timestamp_ms"}`, which is the interpreter's form field for field.
- **Encoding and decoding are now separate questions.** `native_public_json_type` asked both at once, and refused a grounded type because decoding must. `native_json_encodable_type` accepts a grounded type for encoding only. Decoding one stays refused on both tiers: reading JSON never invents sources.
- The embedded plan carries the `Grounded` type.

**Where it applies:** `to_json()` on a value that holds grounded values, and an entry agent's printed result. A prompt or tool argument that holds a grounded value inside a record still crosses on the interpreter only, because those sites share the decode question; that is left as it was and named in the roadmap.

**The three tiers:** this is the slice the frontend gains from. A native server's grounded results now have the same wire shape as the interpreter's, so the UI's source display needs no change. Noted on the roadmap for the frontend session.

**Proof:** one program runs on both tiers and its JSON is compared, with each source's read time set aside: a grounded text, a grounded sum, a list of grounded numbers and an option of one, in a record. The native run has the collector at every allocation and the leak count checked.
