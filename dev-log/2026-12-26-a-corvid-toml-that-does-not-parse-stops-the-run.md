# A corvid.toml that does not parse stops the run

Fixes readiness item 374 (filed by the native session in #1433) and widens it from `[io] root` under `corvid run` to every place that reads a project's `corvid.toml`.

## What was wrong

`load_corvid_config_with_path_for` in `corvid-driver` read a file that does not parse as `None`, the same answer as no file. A compile already caught this: `typecheck_with_sources` asks again through `unreadable_config_for` and reports `E0245`. So `corvid check`, `corvid run`, `corvid build`, `corvid test` and `corvid serve` on a broken file stopped before they ran anything (seen on a `corvid` built from `main` this morning, exit code 1 for each).

Everything that read the settings without compiling first did not stop:

- `crates/corvid-driver/src/run.rs`: `load_recorded_answers`, `answers_dir_for`, `load_rag_embedder`, `load_mcp_servers`, `load_io_tool_policy`, `load_http_trust`, `http_egress_policy_from`, `project_env_for_built_program`, and so `apply_project_config`, which every runtime is built through. An embedder, or a test, that built a runtime this way got the unset policy for every setting: this is what the native session saw for `[io] root`.
- `crates/corvid-driver/src/build/mod.rs` `carry_config_beside`: would have removed the copy beside the binary as if the project had none.
- `crates/corvid-driver/src/build/answers_beside.rs`, `trust_beside.rs`: placed nothing.
- `crates/corvid-driver/src/modules.rs` `inspect_import_semantics`, `summarize_module_file` (`corvid import-summary`, `corvid audit`): summarised without the project's settings.
- `crates/corvid-cli/src/commands/test.rs` `cmd_test_dimensions`: printed "no corvid.toml found" and passed on the built-in dimensions.
- `crates/corvid-cli/src/commands/add.rs` `cmd_mcp_regen`: "no `[mcp.servers.<name>]` in corvid.toml".
- `crates/corvid-cli/src/commands/misc.rs` `fail_on_skill_label_violations`: skipped the skills check.
- `crates/corvid-cli/src/commands/jobs.rs` `native_jobs_tier`: refused already, through a second walk of its own.

Already refusing, unchanged: the built program's loaders in `corvid-runtime` (`ffi_bridge/tokio_handle.rs`, `ffi_bridge/model_exports.rs`, `http_trust.rs`, `llm/answer_source.rs`), the model catalog (`models.rs`, reported by `model_catalog_error`), `add_dimension.rs`, `package_policy.rs`, `corvid-abi-verify`.

## What changed

- **One walk.** `CorvidConfig::load_walking_with_path` in `corvid-types` is the walk; `load_walking` uses it. `corvid_driver::project_config_for` returns `Result<Option<(PathBuf, CorvidConfig)>, UnreadableConfig>`: `Ok(None)` for no file, `Err` for a file that does not parse. `load_corvid_config_with_path_for`, `load_corvid_config_for` and `unreadable_config_for` are built on it, so there is one walk and one parse.
- **Where TOML stopped.** `DimensionConfigError::ParseError` carries `at: Option<(line, column)>`, read from the TOML error's span, and the one-line reason, not the multi-line TOML report. `UnreadableConfig` shows the path relative to the current folder, the line, the column, the reason and what to do. `E0245` gets the same location.
- **Every settings loader refuses.** The `run.rs` loaders above go through `project_config`, and `load_mcp_servers`, `load_http_egress_policy` and `answers_dir_for` now return a `Result`. `apply_project_config` checks first, before any setting is read. The CLI and build sites above call `project_config_for` and stop.
- **The environment does not paper over it.** `CORVID_HTTP_ALLOW` used to be taken before the file was looked at. A broken file is now refused even when the variable is set: the file says more than which hosts.

## Decisions

- **Keep `load_corvid_config_for` returning `Option` for callers that feed a compile.** About forty callers pass the result straight to a compile, which reports `E0245` through the same loader. Changing all of them to `Result` would print the refusal twice and touch files other sessions are editing, with no change to what a person sees. The doc comment says that anything acting on a setting without compiling must call `project_config_for`.
- **`load_io_tool_policy` is left as it is.** #1433 (open) moves its body to `IoToolPolicy::from_environment_or_config`. Every runtime reaches it through `apply_project_config`, which now refuses first. Making it return a `Result` is a follow-up once #1433 has merged, so the two pull requests do not conflict.
- **A path relative to where the command runs**, since that is what a person typed, and absolute when the file is outside it.

## Found, not fixed here

- `load_io_tool_policy` still reads a broken file as no file when called directly, outside `apply_project_config`. Its callers in the tree all go through `apply_project_config`. Make it return a `Result` after #1433.

- `crates/corvid-cli/src/commands/misc.rs` `named_local_model` (used by `corvid new`) reads the freshly written template's `corvid.toml` with `.ok()?`. The file is Corvid's own, just written, so it is left.
- `corvid-runtime`'s model catalog (`ModelCatalog::load_walking`, `models.rs`) walks for `corvid.toml` on its own and parses it as a `toml::Value`. It refuses a broken file (`model_catalog_error`), so nothing is dropped, but it is a second walk. The runtime cannot call the driver; it could call `CorvidConfig::load_walking_with_path` in `corvid-types`.

## Tested

In WSL against the shared target, on this branch:

- `cargo check -p corvid-types -p corvid-driver -p corvid-cli --tests`: finished, no new warnings.
- `cargo test -p corvid-types --lib`: `test result: ok. 798 passed; 0 failed`. Includes the two new tests (a file that does not parse is an error naming its line and column; line and column count from one, in characters).
- `cargo test -p corvid-driver --lib`: `341 passed; 1 failed`. The failure was `tests::native_cache_hits_on_second_call`, whose native runtime build collided with another session's build in the shared target; run alone it passed (`1 passed; 0 failed`). The two new `run.rs` tests (every settings loader refuses a broken file; no file is still the unset policy) pass.
- `cargo test -p corvid-driver --test config_errors --test custom_dimensions --test native_mcp_calls`: `1 passed`, `9 passed`, `2 passed`.
- `cargo test -p corvid-cli --test a_corvid_toml_that_does_not_parse_stops_the_program`: `3 passed; 0 failed`. `corvid check`, `run`, `build`, `test` and `serve` refuse, naming `corvid.toml`, line 2 and the column; `corvid test dimensions` refuses and no longer says "no corvid.toml found"; with no file, `check` and `run --target=interpreter` succeed.
- By hand, before the change, with a `corvid` built from `main`: `check`, `run`, `test`, `build` and `serve` already exited 1 with `E0245`.

Not tested:

- That the new tests fail before the change was not run. The `run.rs` loader test cannot compile against `main` (three loaders changed their return type); `corvid test dimensions` printing "no corvid.toml found" on `main` is read from the code, not run.
- The full `corvid-cli` suite and the native shards were not run locally; CI runs them (`full-ci`).
- `corvid mcp regen`, `corvid run --record`, `corvid import-summary`, `corvid audit` and the jobs commands on a broken file were not run; each goes through `project_config_for`, which the tests above hold.
- macOS and Windows.
