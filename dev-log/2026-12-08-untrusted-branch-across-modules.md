### An untrusted branch cannot reach an approval-requiring call through a module

**Why.** Untrusted content may not choose whether an approval-requiring call runs (tainted methods TM-1): such a call is refused inside a branch an untrusted value chose, directly or through an agent the branch calls. Auditing the imported-call path after the import fix of the same day showed the through-an-agent half stopped at the file's edge, two ways:

- An imported agent called in the branch was never looked into.
- The walk that follows an agent of this file to the calls it reaches followed only names bound to this file's declarations, so an agent that calls an imported dangerous tool, or an imported agent that reaches one, hid it.

Read from the code, not shown on the unfixed compiler. (An imported *tool* called directly in the branch was fixed by the import fix, which gave it the one tool-call check.)

**What changed.** Both places ask one question of the effect analysis that already follows calls across modules: does this callee, in its module and the modules it calls into, reach a dangerous tool or an effect whose trust tier requires a person (`module_callee_needs_approval`, `imported_call_needing_approval`)? The analysis' existing walk is reused; nothing new reads module bodies.

**Decided.** The error names the imported agent (`untrusted content decides whether \`settle\` runs`). The analysis knows that an approval-requiring call is reached, not which one; naming the agent is exact, and naming a guessed tool would not be.

**Three tiers.** Backend and AI: a library's agent that pays, sends or deletes cannot be triggered by what a fetched page says. Frontend: none.

**Proof.** `an_untrusted_branch_cannot_reach_an_approval_requiring_call_in_a_module` in `crates/corvid-driver/tests/imported_call_results.rs`, under both import forms: the imported tool in the branch, the imported agent, a local agent that calls into the module, and an imported agent that reaches nothing, which still compiles.
