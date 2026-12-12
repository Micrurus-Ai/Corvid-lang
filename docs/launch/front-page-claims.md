# What the front page claims, and the test behind each claim

The README says "This README shows only what runs today." This page holds it to that. Each sentence under "Why developers choose Corvid" and each row of the comparison table is listed here with the test that shows it.

The [launch check](../proposals/launch-check.md) reads this page and fails when:

- the README makes a claim with no row here;
- a row here quotes something the README no longer says;
- a row names a test that does not exist.

A sentence that states no fact of its own is marked `rhetoric:` with the rows it rests on.

The check cannot tell whether a test proves its claim. That is judged when a row is written and when it is reviewed: read the test, and if it shows less than the sentence says, change the sentence. The lead example and the one-minute start are not listed here; the launch check runs them.

| Claim | Evidence |
| --- | --- |
| Your types, tables and actions are declared once and used by the database, the API, the interface and the AI. | `crates/corvid-driver/tests/a_renamed_field_is_reported_in_every_layer.rs::the_program_compiles_before_the_rename`; `crates/corvid-cli/tests/readme_example_runs.rs::the_lead_example_runs_as_the_readme_says_and_answers_what_it_shows`; `crates/corvid-driver/tests/callers.rs::an_action_is_found_in_its_form_and_its_assistant_exposure` |
| Rename a field and the compiler shows you every place it touches, across every layer, before anything ships. | `crates/corvid-driver/tests/a_renamed_field_is_reported_in_every_layer.rs::renaming_a_column_is_refused_at_its_use_in_the_ai_the_interface_the_database_and_the_api` |
| Declare an action once, with its inputs and who may use it. | `crates/corvid-cli/tests/serve_actions.rs::an_action_without_a_server_block_is_served_and_reads_json_and_forms`; `crates/corvid-cli/tests/serve_actions.rs::an_assistant_sees_and_calls_only_what_its_person_may_and_the_person_confirms` |
| Corvid serves it to your page's form and as a JSON endpoint, and an AI assistant you allow calls that same action. | `crates/corvid-cli/tests/serve_actions.rs::an_action_without_a_server_block_is_served_and_reads_json_and_forms`; `crates/corvid-cli/tests/serve_actions.rs::an_assistant_sees_and_calls_only_what_its_person_may_and_the_person_confirms`; `crates/corvid-driver/tests/callers.rs::an_action_is_found_in_its_form_and_its_assistant_exposure` |
| There is no separate agent API to build and keep in sync. | rhetoric: rests on the row above |
| Declare what an assistant may read of a screen as a typed record. | `crates/corvid-cli/tests/the_board_tells_an_assistant_what_is_selected.rs::an_assistant_reads_the_cards_and_the_selected_card_as_typed_values` |
| On the task board it receives the cards and the card you have selected as typed values. | `crates/corvid-cli/tests/the_board_tells_an_assistant_what_is_selected.rs::an_assistant_reads_the_cards_and_the_selected_card_as_typed_values` |
| What the record does not name is not sent. | `crates/corvid-cli/tests/the_board_tells_an_assistant_what_is_selected.rs::an_assistant_reads_the_cards_and_the_selected_card_as_typed_values` |
| A prompt is a typed function. | `crates/corvid-driver/tests/native_prompt_json.rs::structured_prompts_read_the_same_on_both_tiers` |
| Ask for a `Priority` and you get a `Priority`, not a string to parse and hope. | `crates/corvid-driver/tests/native_prompt_json.rs::structured_prompts_read_the_same_on_both_tiers`; `crates/corvid-driver/tests/native_prompt_json.rs::a_reply_missing_a_field_is_refused_on_both_tiers` |
| Add `with repair` to a prompt, and if the model answers in the wrong shape, Corvid tells it exactly what was wrong and asks again. | `crates/corvid-driver/tests/native_prompt_json.rs::repairs_follow_with_repair_on_both_tiers` |
| Corvid records model calls, tool calls, time and randomness. | `crates/corvid-runtime/tests/record_interp.rs::refund_bot_interpreter_run_records_trace_jsonl`; `crates/corvid-driver/tests/native_runtime_tools.rs::each_tier_replays_its_clock_reads_ids_and_draws_exactly` |
| `corvid replay` runs a production bug again, step for step, without calling the model. | `crates/corvid-cli/tests/offline_ai.rs::recorded_tool_conversation_and_source_mock_run_offline` |
| "Cannot reproduce" stops being an answer. | rhetoric: rests on the two rows above |
| The compiler works out the worst-case AI spend of a function from your models' prices and token limits. | `crates/corvid-driver/tests/priced_budget.rs::a_budget_at_or_above_the_priced_bound_compiles`; `crates/corvid-types/src/tests.rs::repair_attempts_multiply_worst_case_cost_for_budgets` |
| Set a budget, and code that would exceed it does not compile. | `crates/corvid-driver/tests/priced_budget.rs::a_budget_below_the_priced_bound_does_not_compile` |
| Where no limit is declared, the budget is enforced as the program runs. | `crates/corvid-driver/tests/priced_budget.rs::an_unknown_bound_is_left_to_the_run`; `crates/corvid-vm/src/tests/budgets.rs::spend_through_a_helper_counts_toward_the_callers_budget` |
| Corvid generates a typed TypeScript client, and typed models for Python, Swift and Kotlin, from your code, one command each. | `crates/corvid-cli/tests/generate_sdk_command.rs::one_command_writes_typed_code_for_each_language` |
| Change the server and Corvid lists every caller the change breaks. | `crates/corvid-cli/tests/contract_diff.rs::a_breaking_change_is_reported_with_its_callers_and_fails_the_step`; `crates/corvid-driver/tests/shared_actions.rs::renaming_an_input_reports_every_outside_caller_as_breaking` |
| Tests, mocks, fixtures and AI evaluations are language features. | `crates/corvid-vm/src/interp/test_runner.rs::fixtures_and_mocks_execute_inside_test_runner`; `crates/corvid-cli/tests/test_eval_baseline.rs::evals_run_from_recorded_answers_and_are_reported_before_a_baseline_exists` |
| A recorded production run can become a test. | `crates/corvid-cli/tests/offline_ai.rs::recorded_tool_conversation_and_source_mock_run_offline` |
| When something is wrong, Corvid shows the line and explains why. | `crates/corvid-cli/tests/check_validates_imports.rs::imported_errors_use_the_offending_source` |
| Where it knows the fix, it gives you the line to paste. | `crates/corvid-types/src/tests.rs::error_hint_suggests_the_approve_line`; `crates/corvid-driver/tests/identity_error_shows_a_block.rs::the_smallest_identity_block_compiles` |
| Languages: Corvid | `crates/corvid-cli/tests/readme_example_runs.rs::the_lead_example_runs_as_the_readme_says_and_answers_what_it_shows` |
| Pieces to wire together: One compiler | `crates/corvid-cli/tests/readme_example_runs.rs::the_lead_example_runs_as_the_readme_says_and_answers_what_it_shows` |
| Validation: Declared once on the type | `crates/corvid-cli/tests/serve_actions.rs::an_input_the_types_refuse_is_a_400_naming_the_field`; `crates/corvid-driver/tests/refinements_hold.rs::a_stored_row_that_breaks_a_refinement_is_refused_when_read` |
| AI output: A typed value | `crates/corvid-driver/tests/native_prompt_json.rs::structured_prompts_read_the_same_on_both_tiers` |
| Reproducing an AI bug: `corvid replay` | `crates/corvid-cli/tests/offline_ai.rs::recorded_tool_conversation_and_source_mock_run_offline` |
| AI cost: Checked at compile time | `crates/corvid-driver/tests/priced_budget.rs::a_budget_below_the_priced_bound_does_not_compile` |

## What these tests do not show

Written down so the limits are known, and filed on the [market-readiness list](market-readiness.md):

- **Budgets.** A bound is proven only where every model call has a price and a token limit. Without them the program compiles and the budget is held at run time. The README says so.
- **Swift, Kotlin and Python.** What is generated is typed models. Only TypeScript gets a client with a method per route. The Swift and Kotlin models are compiled and round-tripped in CI, not by `cargo test`, which skips them when the toolchain is absent.
- **Suggested fixes.** Many errors carry the line to paste; not all do, and nothing counts how many.
- **Shared actions.** The tests show a form post, a JSON call and an assistant's call reaching the same action. They do not show a page rendered from the action with `form_for` and the assistant's call in one program.
- **Replay "from production".** The tests replay a trace recorded by `corvid run`. A trace from a served application is the same format; I found no test that replays one end to end through `corvid replay`.
