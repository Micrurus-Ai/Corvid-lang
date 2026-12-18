# What works today

Corvid is pre-1.0. This page says, area by area, what you can build with it now, what is in preview, and what is not built yet, so you learn a limit here and not halfway through your application.

**How to read it.**

- **Works** means it is tested on every change and you can build on it.
- **Preview** means it runs and is tested, and its shape may still change.
- **Not yet** means it is not built. Where your program would need it, Corvid refuses with a message that names it; it never falls back to something weaker without saying so.

**Where it runs.** `corvid serve` and `corvid run` run your program on the interpreter. `corvid build` makes one native program. Most things run on both; the last column says where each does.

A check that runs before every release reads this page and fails when a row names a test that does not exist, so a line here cannot outlive what it describes. It cannot tell whether a test proves its line; that is judged when the row is written and reviewed.

| Area | Today | Where it runs | Evidence |
| --- | --- | --- | --- |
| Pages built from `std:ui`, with a built-in look in light and dark | Works; a built server answers the same page, forms included | `corvid serve`, `corvid build --target=server` | `crates/corvid-cli/tests/pages_look_good_by_default.rs::the_starter_board_has_no_css_or_html_in_its_source_and_is_served_with_the_look`; `crates/corvid-cli/tests/native_routes.rs::a_built_server_answers_a_std_ui_page_as_corvid_serve_does` |
| Your own look for a page | Works with CSS you supply (`ui.styled_page`); Corvid's look then steps aside | `corvid serve` | `crates/corvid-cli/tests/pages_look_good_by_default.rs::a_page_with_no_styling_gets_the_look_and_a_page_with_its_own_is_left_alone` |
| A look declared in Corvid itself (colours, spacing) | Not yet | nowhere | not built: decided as worth doing after launch, in `docs/proposals/pages-look-good-by-default.md` |
| Forms and buttons, checked against the route or action they send to | Works | `corvid serve`, `corvid run` | `crates/corvid-driver/tests/action_forms.rs::a_form_is_checked_against_the_actions_input` |
| Forms and buttons in a native program | Works; `form_for`, `button_for` and `address_for` draw the same text in a built program as on the interpreter, and a built server draws a refused form again holding what was typed, as `corvid serve` does | `corvid run`, `corvid serve`, `corvid build` | `crates/corvid-driver/tests/native_forms.rs::every_form_is_drawn_alike_on_both_tiers`; `crates/corvid-cli/tests/native_routes.rs::a_browser_is_answered_alike_by_both_servers` |
| Rules on a field: a number's range, a length, text that is not blank, or a calc of your own | Works on the interpreter and in a native build, except a calc; a length and `not_blank` are the one pair of rules that can be joined | `corvid serve`, `corvid run`, `corvid build`; a native build refuses a calc by name | `crates/corvid-driver/tests/text_that_is_not_blank.rs::text_of_only_spaces_is_refused_where_a_length_alone_let_it_through`; `crates/corvid-driver/tests/text_that_is_not_blank.rs::a_built_program_refuses_blank_text_as_the_interpreter_does` |
| An address of your own route that the compiler checks (`address_for`) | Works for a route in the same file, with the parts of its path and its query; a route of another file is refused by name | `corvid serve`, `corvid run`, `corvid build` | `crates/corvid-driver/tests/an_address_the_compiler_checks.rs::a_destination_that_does_not_fit_is_refused`; `crates/corvid-driver/tests/native_forms.rs::every_form_is_drawn_alike_on_both_tiers` |
| Database tables, with migrations written from your declarations | Works | `corvid serve`, `corvid run` | `crates/corvid-driver/tests/tables_e2e.rs::table_operations_run_with_revision_checked_writes`; `crates/corvid-cli/tests/migrate_in_a_project.rs::the_commands_the_missing_table_message_gives_work_as_written` |
| Reading and writing a table's row in a native program (`get`, `insert`, `add`, `save`, `delete`, with each conflict), a query's rows (`where`, `order_by`, `descending`, `take`) and its ungrouped totals (`count`, `sum`, `min`, `max`, `keys`), and `atomic:` blocks | Works for a table whose columns hold no `Secret`, `Embedding` or `Grounded` value and that is not `grounded`; a `try` catches a database's failure; an `atomic:` block commits together and a `?` that leaves it rolls it back, as on the interpreter; a query's grouped stages (`count_by`, `sum_by`, `by_key`) and `nearest` are refused by name. A library runs them, and a database's failure returns to its host as the call's status. A built server runs them in its routes, and refuses to start while a declared table is missing or behind its declaration, as `corvid serve` does. A job runner runs them in each job, and refuses to run its job while a declared table is missing or behind, in the job workers' words | `corvid build`, `corvid build --target=server`, `corvid build --target=jobs`, `corvid build --target=cdylib`, `corvid run` | `crates/corvid-driver/tests/native_table_reads.rs::a_row_read_with_get_is_the_same_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_table_reads.rs::a_try_catches_a_failing_read_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_table_writes.rs::every_write_and_its_conflicts_are_the_same_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_table_queries.rs::a_querys_rows_are_the_same_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_table_queries.rs::a_try_catches_a_failing_query_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_table_queries.rs::every_ungrouped_aggregate_is_the_same_on_the_interpreter_and_built`; `crates/corvid-driver/tests/native_atomic_blocks.rs::an_atomic_block_commits_or_rolls_back_alike_on_both`; `crates/corvid-cli/tests/built_server_tables.rs::a_built_server_reads_and_writes_rows_as_corvid_serve_does`; `crates/corvid-cli/tests/built_server_tables.rs::a_built_server_refuses_to_start_until_its_tables_are_migrated`; `crates/corvid-driver/tests/native_job_runner_tables.rs::a_job_reads_and_writes_rows_as_the_interpreter_does`; `crates/corvid-driver/tests/native_job_runner_tables.rs::a_runner_started_directly_refuses_until_its_tables_are_migrated`; `crates/corvid-driver/tests/library_tables.rs::a_library_reads_and_writes_rows_as_the_interpreter_does`; `crates/corvid-driver/tests/library_tables.rs::a_library_whose_table_is_missing_returns_the_failure_to_its_host` |
| Sign-in, roles and permissions | Works | `corvid serve` | `crates/corvid-cli/tests/the_board_adds_a_card.rs::an_editor_adds_a_card_and_a_viewer_cannot`; `crates/corvid-cli/tests/serve_dev_sign_in.rs::the_page_signs_a_local_user_in_with_the_roles_ticked` |
| One action used by a page, a JSON endpoint and an assistant you allow | Works | `corvid serve` | `crates/corvid-cli/tests/serve_actions.rs::an_assistant_sees_and_calls_only_what_its_person_may_and_the_person_confirms` |
| Prompts that return a typed value | Works | interpreter and native | `crates/corvid-driver/tests/native_prompt_json.rs::structured_prompts_read_the_same_on_both_tiers` |
| Running with no API key, from recorded answers | Works | interpreter and native | `crates/corvid-cli/tests/first_run_offline.rs::a_new_projects_ai_step_runs_with_no_api_key`; `crates/corvid-cli/tests/first_run_offline.rs::a_new_projects_ai_step_runs_natively_from_its_recorded_answers` |
| Model providers: Claude, OpenAI, Gemini, a local model through Ollama or loaded from a file, and any server that speaks OpenAI's API, such as Mistral | Works. A model that writes its reasoning before its answer is read correctly, and a typed answer's kind is written before its contents so a model held to a schema chooses the right one | interpreter and native | `crates/corvid-runtime/src/llm/openai.rs::an_answer_in_parts_is_read_without_its_reasoning`; `crates/corvid-runtime/src/llm/written_order.rs::a_variant_is_named_before_its_fields` |
| A typed answer streamed item by item | Works with OpenAI, Anthropic, Gemini and Ollama | interpreter | `crates/corvid-driver/tests/hosted_typed_streams.rs::anthropic_streams_a_typed_answer_as_items`; `crates/corvid-driver/tests/hosted_typed_streams.rs::openai_streams_a_typed_answer_as_items` |
| Several models voting on a typed answer streamed item by item (`ensemble` on a `Stream<T>` prompt) | Works on the interpreter, where a recorded run also replays. A built program refuses it by name until [#924](https://github.com/Micrurus-Ai/Corvid-lang/issues/924) | interpreter | `crates/corvid-vm/src/tests/dispatch.rs::a_streamed_ensemble_of_typed_items_votes_on_whole_answers`; `crates/corvid-driver/tests/native_prompt_streams.rs::a_streamed_ensemble_votes_before_the_loop_reads_it_on_both_tiers` |
| Approvals: a request held for a reviewer, whose result the requester then reads | Works | `corvid serve` | `crates/corvid-cli/tests/the_requester_reads_what_their_request_returned.rs::the_requester_reads_the_result_and_only_while_they_may_still_ask` |
| Approval prompts show the risk declared by `@approval` | Works on the interpreter. A built program still shows `risk: not declared` until [#863](https://github.com/Micrurus-Ai/Corvid-lang/issues/863) lands. | `corvid run`, `corvid serve`, `corvid test` | `crates/corvid-cli/tests/declared_approval_risk.rs::the_prompt_shows_only_the_active_actions_declared_risk` |
| Replaying a recorded run without calling the model | Works | interpreter and native | `crates/corvid-cli/tests/offline_ai.rs::recorded_tool_conversation_and_source_mock_run_offline` |
| A server built into one native program | Works for the routes native code can run; a route it cannot run is refused at build, by name | `corvid build` | `crates/corvid-cli/tests/native_routes.rs::the_built_server_answers_every_request_as_corvid_serve_does`; `crates/corvid-cli/tests/native_routes.rs::a_route_native_code_cannot_run_yet_is_refused_at_build_by_name` |
| Sign-in, approvals and actions in a native server | Not yet | nowhere | not built: in progress as the native-callers work on the roadmap |
| A line of setup between two assertions of one `test` or `eval` | Not yet; the compiler refuses it and says to move the line up or start another test | nowhere | `crates/corvid-syntax/tests/setup_comes_before_the_first_assert.rs::a_line_of_setup_after_an_assertion_is_refused_with_what_to_do` |
| Corvid compiled for the browser: components, canvas drawing, offline editing | Preview | the browser, as WebAssembly | `crates/corvid-cli/tests/build_wasm.rs::cli_build_wasm_emits_module_loader_types_and_manifest` |

## What this means for an application like the starter board

`corvid new board` gives you a task board with sign-in, a database table, drag and drop, and an assistant that plans and moves cards. Every part of it is in the rows marked **Works**, and all of it is written in one Corvid file. It runs with `corvid serve`. It cannot be built into a native program yet: native code refuses a `match` arm that saves a table row (`Card.save(...)` in `move_card`).

**Which models the board's assistant was checked with.** On 2026-12-15 the board was used through `corvid serve` with ten messages (plan a goal, add a card, move one card, move several in one sentence, a question, a thank-you), once per model:

| Provider | Model | Messages that did what was asked |
| --- | --- | --- |
| Claude | Opus 5.5, Sonnet 5.5, Haiku 5.5 | 10 of 10 each |
| OpenAI | gpt-5.5 | 10 of 10 |
| OpenAI | gpt-5.4-mini, gpt-4o | 9 of 10 each |
| OpenAI | gpt-4o-mini | 7 of 10 |
| Mistral | mistral-large | 10 of 10 |
| Mistral | mistral-small | 7 of 10 |

The large model of every provider tried does all of it. The smallest models miss most often on one sentence that moves several cards by their place on the board. This was one run per model, started by hand, so a difference of one message is not a finding. Gemini was not tried. The check is `scripts/try_board_with_a_live_model.py`; it calls a paid model, so it runs when someone starts it and not on every change.

## Where the detail is

- What each release adds: [the roadmap](../../ROADMAP.md).
- What may change between releases, and how you will be told: [stability](../stability.md).

The project also keeps its own working lists in the open. They are written for the people who build Corvid, and nothing in them is needed to use it: [what is being fixed before launch](../launch/market-readiness.md), and [the test behind each claim the README makes](../launch/front-page-claims.md).
