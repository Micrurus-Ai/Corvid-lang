# `corvid run` on the native tier reads the project's settings

Readiness item 320, found while building 316.

## What was wrong

A built binary reads its configuration from the `corvid.toml` beside it, or from the file `CORVID_CONFIG` names (config location CL-1). That is right for a binary someone deploys. `corvid run` builds the binary into its build cache and named no file, so the binary looked for one in the cache and found none. `corvid run` chooses the native tier by default whenever a program can build. A program calling an MCP server declared in the project's `corvid.toml` therefore answered "MCP server `explainer` is not configured" under `corvid run`, and answered from the server under `corvid run --target interpreter`. The model catalog and the other settings a binary reads from that file were missed the same way. Recorded answers were already passed on by name.

## What changed

`run_via_native_tier` passes the project's `corvid.toml` as `CORVID_CONFIG`. It finds the file as the interpreter finds it for the same source, through `load_corvid_config_with_path_for`. A file the person named with `CORVID_CONFIG` is left as it is.

## Tested

- `config_location::corvid_run_reads_the_projects_file_on_both_tiers` runs a program that calls the project's declared MCP server with `--target interpreter` and with `--target native`, and compares the answers. Without the change, the native run answered "not configured".
- These pass too: `config_location`'s other three tests, `a_value_chosen_by_a_condition`, `first_run_offline`, `native_connectors_run`, `offline_package`, `unrecorded_answer_falls_back` and `a_built_program_follows_its_answers_line` in `corvid-cli`, and `native_connectors` and `run_without_a_c_compiler` in `corvid-driver`.

## Not tested

- A project whose `corvid.toml` path is not valid UTF-8. The path is passed as text.
