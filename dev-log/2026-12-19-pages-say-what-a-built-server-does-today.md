# The pages say what a built server, a calc rule and a test's fallback notice do today

Testers on 0.2.6-beta.2 found pages that had fallen behind the tool. Pages only; no source changed.

## Why

Six things a tester read were not what the tool did:

- The field-rules reference and the types chapter said a native build refuses a program with a calc rule. It has run them since the calc-rule work for built programs and built servers merged.
- The CLI reference said a built server always answers a failure as JSON and has no failure page, and that it names "the one" missing setting. It answers a browser as `corvid serve` does, and names every missing setting at once.
- The backend guide said to `cd target/server; cargo run --release`, gave `0.0.0.0:8080` as the default and `PORT` as the setting. The build makes the binary itself, the default host is `127.0.0.1`, and the settings are `CORVID_HOST` and `CORVID_PORT`.
- The recorded-answers reference said a test that checks a fallback's answer "passes quietly", and that a fallback "prints the question and the line to paste". A tester's passing test printed the one-line notice, and no test prints the question.
- The same page said only that a `String` is quoted in a prompt's question. A `Decimal` is quoted too and an `Int` is not, so a hand-written line did not match.
- The README, the install chapter and the building chapter said Rust is not needed, without the one exception: building a server.

## What changed

- `docs/reference/field-rules.md`, "What is not built yet": a native build runs a calc rule where a value is built or a field assigned, and a built server on a route's query, form and body and an action's input. What is still refused is named: a type with a calc rule read from a tool's or a model's answer or a job's argument (native), and `from_json` and a table's row (both engines).
- `docs/book/05-types.md`: the same, in the paragraph that lists where a calc rule holds.
- `docs/reference/cli.md`, "Built servers": the build needs Rust and says so; the default host and port; a browser is answered as `corvid serve` answers it, with a refused action form coming back holding what was typed; every missing setting is named at once; a new line on `CORVID_RECORDED_ANSWERS_DIR`.
- `docs/guides/backend.md`, "Building and running": run `./target/server/main_server`; `CORVID_HOST` and `CORVID_PORT`; `127.0.0.1:8080`; a link to the CLI reference for the rest. The sentence that each reference app ships a pre-rendered server tree is gone: none does.
- `docs/guides/auth.md`: every missing setting is named, not one.
- `docs/reference/recorded-answers.md`: how each type is written into `asked`; when `corvid test` prints its one-line notice and the one case where it does not.
- `docs/book/15-testing.md`: a new short section, "Prompts in a test", that says the same and links to the reference.
- `README.md`, `docs/book/01-install.md`, `docs/book/16-building.md`: Rust is needed to build a server, and for nothing else a user does.

## Decisions

- **A refused form posted to a route is described as it is on `main`**: the failure page, on both servers. The change that brings such a form back holding what was typed is an open pull request, so the page does not claim it.
- **The published notes for 0.2.6-beta.2 are left as they are.** They say a test that checks the fallback's answer "is told nothing". That is true only for the fallback's own answer; see below.

## Found on the way

- **The fallback notice is printed for a check most authors would call "checking the fallback's answer".** `assert area_name(area_of("...")) == "Not sorted yet"`, where `area_of` holds the `try ... else` and `area_name` turns its answer into text, prints the notice on a passing test. The code means to do this (`crates/corvid-vm/src/interp/test_fallbacks.rs`, and the test `checking_a_different_value_does_not_hide_a_missing_recording`): only the fallback's own value, compared with `==`, counts as expected. The pages now say so. Whether a value another agent made from the answer should count is a design question, not settled here.
- `docs/reference/stdlib/json.md` says prompt structured output uses an internal envelope for `Option`. `crates/corvid-vm/src/interp/prompt/model_json.rs` says a prompt exchanges the public form. Not changed: not checked far enough to know which is right.

## Tested

Nothing was run: this change is pages only and no build was made. Each sentence was checked by reading:

- Calc rules: the "Rules on a field" row of `docs/reference/what-works-today.md` and the tests it names (`calc_rules_native.rs`, `native_route_calc_rules.rs`).
- A browser's answers: `native_routes.rs::a_browser_is_answered_alike_by_both_servers`.
- Missing settings: `native_routes.rs::a_built_server_names_every_missing_setting_at_once`.
- Rust: `doctor.rs::a_server_build_without_rust_says_it_needs_rust_before_any_work`, `SERVER_BUILD_NEEDS_RUST` in `crates/corvid-driver/src/build/mod.rs`, and `corvid doctor`'s line in `doctor_cmd.rs`.
- Host, port and the binary's name: `server_render.rs` (`CORVID_HOST`, `CORVID_PORT`, `127.0.0.1`, `8080`, `server_binary_path_for`) and `build_server_to_disk`, which runs cargo and copies the binary out.
- Recorded answers in a built server: `native_route_recorded_answers.rs`.
- The notice: `test_fallbacks.rs`, `test_runner.rs` (`eval_bool_assertion`), and the six tests at the end of `unrecorded_answer_falls_back.rs`.
- A parameter in a question: `to_model_text` in `model_json.rs` writes its public JSON; the mapping is the table in `docs/reference/stdlib/json.md`.

## Not tested

- The drift tests over the pages (`messages_name_no_internal_tasks`, `docs_drift_gate`, `book_snippets_compile`) were not run here; CI runs them.
- That a value passed through a second agent prints the notice was worked out from the code, not from a test of that exact shape.
- How a choice parameter is written into a question was not checked, and the page does not say.
- No development sign-in in a built server: no test was found; the rendered server and its runner contain no such route.
