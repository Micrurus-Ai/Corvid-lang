### Native builds hold a model's `Outputs` record (NL-2c)

Native code called only models with one output (NL-2b). A model with several outputs returns `detector.Outputs`, and native code had no form for it. Now it does. [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- **One record per model.** `model_outputs_record` rewrites each distinct `model.Outputs` into an ordinary native record before ownership analysis, as `Response` and `RegexMatch` are rewritten, so field reads, reference counting, slots, `==` and the JSON form apply unchanged. Each record is named `detector.Outputs`, with a field per output in the file's order, and its id comes from a new reserved band, `corvid_types::MODEL_OUTPUTS_RECORD_IDS`. A test checks that the band overlaps no reserved id, no other band and the unresolved id.
- **The call.** `corvid_model_call_record` runs the model once through `Runtime::call_model`, the interpreter's path, then builds the record from its decode plan through the new `native_value_from_json_checked`. An output that does not fit its declared tensor type stops the program naming the model, never with the panic reserved for values the runtime made itself. `corvid_model_call` and it share one `run_model`.
- **`native_ability`** accepts a model with several outputs. The JSON check gives `model.Outputs` a form when each output has one, because native ability reads the program before the rewrite.

**Proof:** `a_native_build_holds_a_model_s_outputs_as_its_record_and_replays_it` (engines on) covers fields read by name, the record passed to a function and its JSON form. It checks that the answer equals the interpreter's, that the native trace records the model call once, and that a native replay of that trace answers the same: the native replay test NL-2b filed. Also the model tests with engines (8 and 7), `the_model_outputs_band_holds_no_reserved_id`, the codegen library tests (63), the native-ability tests (44) and a clean workspace check.

**Found while here:** `UNRESOLVED_DEF_ID` (`u32::MAX - 1000`) lies inside the `Response` record band. The `Response` record of the 64,531st distinct body type would share its id, which no real program reaches. The new band's test checks for it; the `Response` band's does not yet.
