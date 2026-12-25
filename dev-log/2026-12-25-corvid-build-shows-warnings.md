# `corvid build` shows the warnings `corvid check` shows

Readiness item 441, found by #1333 (item 383).

## What was wrong

`corvid build` rendered only `out.diagnostics`, the errors. The build compiled through `compile_to_ir_with_config_at_path` (native, jobs, server) or `build_frontend_bundle` (cdylib, staticlib, wasm), and both dropped the checker's warnings and lowering's notes. So W0102, W0103, W0214 and every other warning `corvid check` shows never appeared on `corvid build`, and a developer who only built never learned of them.

## What changed

- **One list of warnings.** `pipeline::program_warnings` is the checker's warnings without those that follow from a syntax error. `corvid check`'s pipeline (`compile_front_at_path`), `compile_with_config` and the build's front end all read it, where each had its own copy of the mapping before.
- **Native, jobs and server builds compile through check's own pipeline.** `compile_checked_at_path` (new, public) is `compile_front_at_path`, the function `corvid check` runs, keeping the IR. `build_native_entry` compiles with it in place of `compile_to_ir_with_config_at_path`, so the build has the same warnings, lowering's notes included, whether it builds or stops.
- **Library and wasm builds** (`build_frontend_bundle_with_parser`) take `program_warnings` and lowering's notes (`lower_driver_file_with_notes` in place of `lower_driver_file`); a refusal carries its warnings (`FrontendRefusal`).
- Every build output (`NativeBuildOutput`, `ServerBuildOutput`, `TargetBuildOutput`, `WasmBuildOutput`) has `warnings`.
- **One renderer.** `commands::misc::show_warnings` prints warnings with `render_all_pretty_warnings` to stderr. `corvid check` and every `corvid build` target call it, before the build says what it wrote or what stopped it. The `web` target shows the warnings for `src/main.cor`, compiled with `compile_checked_at_path`.

## Decisions

- **Stderr.** `corvid check` prints its warnings to stderr, and what a build prints on stdout (`built: ...`) may be read by scripts. stdout is unchanged.
- **A warning never stops a build**: the exit codes are as before.
- **Thread the warnings through, do not check twice.** Running `corvid check`'s pipeline first in the CLI would have compiled every program twice. The native build now compiles once, through the very function check uses.

## Found on the way

- `corvid run` and `corvid serve` show no checker warnings either. #1333's note said they did; `render_all_pretty_warnings` was called only by `corvid check`. Not the same change: neither keeps the warnings of the compile it runs (`compile_to_ir_with_config_at_path` and the serve path drop them). Filed in the PR for the readiness list.
- The `web` target does not show warnings for `src/events.cor`: it is compiled with the generated component handlers appended, and their warnings would point at generated lines. Filed with the above.

## Tested

See the pull request.
