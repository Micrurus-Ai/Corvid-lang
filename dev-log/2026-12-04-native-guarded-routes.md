### Native prompts run guarded routes (GR-1)

A prompt whose `route:` chooses a model by its input (`account.tier == "enterprise" -> careful`) ran only on the interpreter; native code refused it by name. It now runs natively, choosing the same arm, recording the same `ModelSelected` event and sending that arm's model's sampling ([design](../docs/proposals/native-prompt-routes.md)).

**How:**
- `route_lift` lifts each guard into an agent, `__corvid_route_<prompt>_arm_<i>(prompt params) -> Bool`, which returns the guard. It is named like a lifted arm, so the trace records no frame for it, as the interpreter records none.
- The outage plan maps each guarded prompt to its arms.
- The outage expansion already hoists every prompt call into its own `let`. Before that, `choose_route_arm` binds the call's arguments to locals, calls the guards in order in `if` statements that assign the arm (`_` ends the chain, -1 when none held), and sets the call's new `IrCallKind::Prompt::route_arm`. The ownership pass runs after, so the guards' retains and releases are placed like any call's.
- Lowering picks the arm's model name and sampling with selects over the arms, and passes the arm to `corvid_prompt_call_typed`, -2 when none held. The runtime records the selection through `Runtime::select_named_model_recorded` (#235), or fails with `NoMatchingRoute`, the interpreter's error.

**Narrowed:** a guard that can fail (it calls a tool or a prompt) is refused by name, because its call is placed after the expansion's own hoisting; GR-2 widens it.

**Proof:**
- `a_guarded_route_chooses_the_same_arm_on_both_tiers`: a record-field guard holds for one call (arm 0) and the other call falls to `_` (arm 2). Both tiers give the same answer, the same `ModelSelected` arms and the same per-arm sampling (0.1 and 0.7), and the native run releases every allocation with the collector at every allocation.
- `a_route_with_no_matching_arm_fails_on_both_tiers`: both tiers fail with the same `NoMatchingRoute` message.
- The `native_ability` test now runs a guarded route natively.
- Driver (257), native parity (306), native replay, interpreter (300) and WebAssembly (19) unit tests pass.
