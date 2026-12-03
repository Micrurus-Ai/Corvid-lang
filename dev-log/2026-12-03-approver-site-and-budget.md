### An approver in a library sees its site and the budget left

OA-2 gave approvers `ApprovalContext.budget_left: Option<Decimal>`, but in a library every approval reached the approver with only its label: no agent, file or line, and the budget `None`, because no C entry point carried them.

**Now:**
- **The site's line is in the ABI.** `AbiDeclaredAt.source_line` records the line each approval site starts on, computed by the emitter's own `source_line`. Older descriptors read it as 0.
- **The library fills the site.** `library_site` in the approval bridge takes the agent and line from the library's approval sites, and the file from the descriptor's `source_path`. When agents in more than one place ask the same label, it names none of them rather than guess which one is asking.
- **The budget is the agent's own.** `observation_handles::budget_left()` is the least that any open `@budget` still allows, never below zero, exact. An approval asked inside an agent with `@budget($0.50)` sees `Some(0.50)` before anything is spent. One asked before the agent runs, by the check a library makes up front, sees `None`, since no budget is open yet.

**Decisions:** the budget is read from the running code's observation scopes rather than passed through the C API, because the library already tracks it exactly; a C field would be a second copy a host could get wrong.

**Proof:** `an_approver_in_a_library_sees_the_site_and_the_budget_left` builds a library with a `@budget($0.50)` agent whose approval argument is computed inside it, so the approval itself asks. The approver allows it only when the agent, line and file are right and the budget left is exactly `0.50`. Expecting `0.49` instead refuses it, which shows the test reads the value. `budget_left_is_the_tightest_open_budget` covers nested budgets and an overspend. The ABI crate, the runtime unit tests and `cdylib_catalog` pass.

**Also fixed (own commits):**
- A pre-approval the agent never used stayed at the front of the queue, which is matched from the front only. Every later call was then asked twice: before its agent ran, and again at the approval itself. The call now forgets its own unused pre-approval when it ends. `an_unused_pre_approval_does_not_make_later_calls_ask_twice` counts a host approver's answers: without the fix the third call was asked twice.
- The approver's error for an argument that does not decode named a record `struct`; it now uses `IrFile::type_name`.
