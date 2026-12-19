# A calc-checked answer from a tool or a model builds for native code

**What.** A program whose tool or prompt answers with a type that has a calc rule on a field (`title: String where short`) was refused by `corvid build`. Both engines already refuse every such answer at decode with the same sentence ("expected a value the calc `short` accepts, which decoding cannot check yet"), so the build refusal kept a program off native code for no difference in behavior. `native_decoded_rules` no longer counts tool and prompt return types among the types a program decodes; a job's argument still does.

**Proof.** `crates/corvid-driver/tests/a_calc_checked_answer_is_refused_alike.rs` runs a model's answer (through the mock adapter) and a tool's answer (through the test tools library) on the interpreter and as a built binary and holds the two refusals equal. The unit test `a_calc_checked_answer_from_a_tool_or_a_model_is_native` in `native_ability.rs` fails with `CalcRefinement { slot: "Ticket.title", calc: "short" }` against main's rules file and passes after.

**Found.** The integration test alone could not prove the tool case: with a tools library, the public `native_ability` has no tools, so the test skips that check and `build_or_get_cached_native` does not run it. The unit test on the tools-aware check covers it.

**Not changed.** No answer under `corvid serve`. Running the rule on a tool's or a model's answer (so a value the rule accepts is read) would change what a program gets there; it stays on the backend roadmap with `from_json` and a table's row.

**Tested.** The two integration tests and the unit test, before and after. `cargo check --workspace --all-targets`. Not run locally: the full workspace test suite; CI runs it.
