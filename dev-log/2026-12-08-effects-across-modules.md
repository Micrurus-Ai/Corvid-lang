### An imported tool, prompt or agent keeps its effects (security fix)

**What was wrong.** A call to a tool, prompt or agent imported from another `.cor` file lost what its effect row says about its result. Untrusted text fetched by an imported tool reached a dangerous tool with no error:

```corvid
import "./web" as web

agent run(url: String) -> String:
    page = web.fetch_page(url)      # `uses web_content`, `data: untrusted`
    approve Pay(page, 100.0)
    return pay(page, 100.0)         # compiled; in one file it is E0115
```

Shown with a probe before the fix: the one-file program was refused, and the same program split across two files compiled, under `import ... as` and `import ... use` alike. This shipped in v0.2.0.

**Why.** `checker/import_call.rs` held a hand-written "mirror" of the tool-call check. The copy typed the arguments and derived the approval requirement, and stopped there: no sink rule, no rule for a branch chosen by untrusted data, and no grounding or untrusted mark on the result. A prompt and an agent had less. It also read the module's effect row against the importing file's registry, which holds only a module's public effects, so an effect private to the module derived nothing, including the approval a `trust: human_required` tier requires.

**The fix.**

- One check for a tool call. `check_external_call` takes the module a tool is declared in; the imported arm calls it. Types in the signature and the effect row are read in that module.
- One rule for a prompt's answer (`prompt_answer_type`): grounded, uncertain, untrusted by its effect, untrusted by an untrusted argument. Local and imported prompts both call it.
- An imported agent's result is grounded or marked as a local agent's is.
- Each module's effect registry is built once (`module_effect_registry`): its own effects, private ones included, and its imports' public ones. Effect analysis and costing each had their own copy of that rule and now call it.

**Decided.** A constant-argument refinement check on parameters stays local-only for now, as it was; it reads the parameter's declaration in this file's context.

**Three tiers.** Backend and AI: an agent that calls a library's tool is held to the library's declared trust and data rules. Frontend: an action built from imported tools shows the confirmation its trust tier requires.

**Proof.** `crates/corvid-driver/tests/imported_call_results.rs`, each case under both import forms: an untrusted tool's text, an untrusted prompt's answer, a plain prompt given untrusted text, an agent's result, `trusted(...)` still the way through, the approval a private effect requires, and a grounded tool's result type. `corvid check` over every `.cor` file in the repository.

**Found and filed.** The pass that proves a source on every return path of an agent declared `-> Grounded<T>` does not look into a module, so returning an imported grounded tool's answer is refused. It refuses a correct program, never accepts a wrong one. On the roadmap.

**Shown on the released binary, 2026-12-08.** Three probe programs were checked with the published `corvid 0.2.0 (dbed2d1)` and with `main` at `737b66d8`. 0.2.0 answered "no errors" to each; `main` refuses each: untrusted text from an imported tool passed to a dangerous tool (`E0115`), an imported tool whose `trust: human_required` effect is private to its module called with no `approve` (`E0109`), and an imported agent that approves and pays called inside a branch an untrusted value chose (`E0119`).
