### Native prompts refuse the clauses they used to drop

**Found while building native local models NL-4:** native prompt lowering sent every prompt to the runtime's default model with only its template. A prompt's `route:`, sampling (`with temperature`, `top_p`, `max_tokens`), conversation and history, `min_confidence`, caching, judge guard, `escalate_to`, `calibrated`, required capabilities, `progressive`, `rollout`, `ensemble` and `adversarial` were all dropped silently. A program using any of them compiled natively and ran a different program. This breaks the rule to narrow by refusing, never by degrading.

**Now:** `corvid_codegen_cl::prompt_support` decides, in one place, which clauses native code honours. It honours the template, an unconditional `route: _ -> model` (now sent to that model), repair, decoding, grounding, `cites strictly` and `with batch`. Every other clause is refused by name: by `native_ability`, so `corvid run` takes the interpreter and says why, and by lowering. Widening each clause through the runtime's own dispatch is filed first in its roadmap section.

**Proof:** `a_prompt_clause_native_code_ignores_is_refused_by_name`. A plain prompt and `route: _ -> fast` run natively; a guarded route and `with temperature` are refused, each named by its clause. Native prompt parity (10), native replay (8) and the driver library tests pass.

**CI:** the reference demo pack built `examples/model_provider_routing` natively. Its prompt routes with guards, so that native binary had been sending every call to the default model. The demo step now runs `corvid check`, and its `corvid run`, tests and evals run on the interpreter, which routes it.
