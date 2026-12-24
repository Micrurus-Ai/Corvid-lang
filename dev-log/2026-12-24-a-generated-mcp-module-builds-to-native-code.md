# A generated MCP module builds to native code

Readiness item 318, found while building 316.

## What was wrong

`corvid add mcp` wrote each tool's wrapper to build its arguments with the JSON builder (`json_object_new`, `json_object_set_*`, `json_object_finish`). Native code refuses `JsonBuilder` by name, so `corvid build` refused any program that imported a server's typed module. That module is how the guide teaches calling a server. `corvid run` fell back to the interpreter for it, and a native job runner asked for a tools library it did not need.

The generator had three smaller faults of the same kind:

- It wrote the server's names into string literals unescaped. A key or tool name holding `"` or `\` gave a module that did not compile.
- Two tools whose names read alike once sanitized, such as `list-items` and `list_items`, got two wrappers with one name.
- Its own keyword list could miss a word the lexer reads as a keyword.

## What changed

Each wrapper declares a record for its tool's arguments and sends `Record(...).to_json()`. `to_json()` compiles on both tiers through the one public JSON mapping. A key that is not the field's name is kept with `@json(key:)`, so the server receives the key it declared. Keys come out in sorted order, as they did from the builder.

Two alternatives were set aside:

- **Build `JsonBuilder` in native code.** That needs a mutable shared object in the native runtime for a surface the module does not need. A record is typed, shorter to read, and already native.
- **Concatenate the JSON text.** That puts escaping back in generated code, which the guide promises never happens.

The other fixes:

- Names are written by `corvid_syntax::string_literal`, new beside the lexer and the inverse of the escapes it reads. A unit test lexes the written literal back to its text.
- A second wrapper whose name is already taken gets `_2`, and its record gets a name of its own.
- A sanitized name the lexer does not read as a plain name gets `_tool`, as listed keywords did. Names that compiled before keep their spelling.

## Tested

- `a_generated_mcp_module_runs_alike_on_both_tiers` runs `corvid add mcp` against `corvid mcp serve`. It runs a program that calls the typed wrapper with `corvid run --target interpreter`, builds the program with `corvid build`, and compares the two answers. Without the generator change, `corvid build` failed.
- `mcp_codegen`'s unit tests: the record and its call, `@json(key:)` for `per-page` and `Owner`, escaped names, distinct wrappers and records for alike names, and a generated module that typechecks.
- Merged locally with #1286, these pass: `a_job_runs_with_its_projects_settings`, `a_served_action_reaches_its_mcp_servers` and `config_location`. Without #1286, the first two fail on `main`. With the builder gone, `corvid run` builds these programs natively, and on `main` the native tier does not read the project's `corvid.toml` yet. This change therefore lands after #1286.
- `corvid-syntax` lib, `corvid-driver` lib, `stdlib_configuration`, `package_help`, `docs_drift_gate` and `book_snippets_compile` pass.

## Not tested

- A server reached over HTTP (`--url`). The generated module is the same; the test uses stdio.
- `market_watchlist::every_recording_replays_without_python_or_the_price_tool` fails on this machine on `main` without this change, with a 500 from the handler. It is not touched here.
