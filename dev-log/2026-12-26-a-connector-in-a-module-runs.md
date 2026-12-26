# A connector declared in a module runs, on both engines

Market-readiness item 366. A module that declared a `connector` and a `public agent` calling its operation checked clean, but `corvid run` stopped at the call with "no handler registered for tool `fetch`", and `corvid build` refused it as a tool call needing `--with-tools-lib`. The same connector in the root file ran on both.

## Cause

`corvid_ir::lower_with_modules` lowers each imported module and copies its types, tools, prompts, agents, model imports and models into the program's `IrFile`, but not its `connectors`. The operation's tool arrived; its connector record did not. Everything that tells a connector operation from a plain tool reads `IrFile::connectors`: the interpreter's dispatch by id (`connector_ops_by_id`), the runtime's real-mode specs (`connector_calls_from_ir`), the startup checks, the native gate (`native_ability`'s scan context and codegen's `host_tools`), and the specs a built program embeds (`connector_calls_json`, registered by `corvid_register_connectors`). So the operation was a tool with no handler on one engine and a host tool on the other.

## What changed

- `crates/corvid-ir/src/lower.rs`: a module's connectors are added to the program's, beside its tools. Each operation's `tool_id` is already remapped into the program's ids by the module's lowerer. This is the one path every consumer reads, so nothing else registers module connectors a second time; the interpreter, the runtime, the startup checks, the native gate and the built program's embedded specs all see them as they see the root file's.
- `crates/corvid-driver/src/pipeline/connector_names.rs` (new): the rule for names across files, below. Called from `typecheck_imported_modules`, beside the program-wide model-name rule (E0341).
- `crates/corvid-driver/src/error_reference.rs` and `docs/reference/errors.md`: E0345.
- `docs/reference/stdlib/http.md`: a section "Connectors in modules". `docs/reference/what-works-today.md`: the connector row says a module's connector runs and names the new test.

## The name rule

Both engines run a connector operation by its name: the runtime looks the call up in one table of specs keyed by operation name (`Runtime::connector_calls`), ahead of the program's tool registry, and a built program embeds the same table. A connector's mode, credential and hosts are checked by the connector's name. Qualifying names by module would change that table's key on both engines and in the embedded specs, and a trace and a replay name the operation as written; refusing keeps one name meaning one thing everywhere, as a model name does (E0341).

So each is one name across the program, refused when checked with E0345, which names the other file:

- two files may not declare connectors of one name;
- two files may not declare connector operations of one name;
- a connector operation may not have the name of a tool declared in another file, since the runtime would run the connector for the tool's call.

The error is given at the declaration met second: the root file first, then the modules in the order of their paths. A module imported by two files is one declaration (it is one entry, by path). Within one file, the resolver already refuses a duplicate.

Alternatives: qualify by module (`web.fetch`) in the specs table. Rejected for now: it changes the key the native runtime reads (the native session's area) and the names in recorded traces, for a case a rename fixes. If many teams' modules come to collide, qualifying is the stronger design and would be its own slice.

## Three tiers

The backend gains connectors kept in their own module, as a large application needs. An assistant reaches the same operation through the same declared agents; nothing new is exposed to it. The interface is unaffected.

## Native

No change in `corvid-codegen-cl` or `ffi_bridge` was needed: codegen embeds `connector_calls_json(ir)` and `host_tools` reads `ir.connectors`, both of which now hold a module's connectors. The test runs the program as a built binary.

## Tested

In WSL, against the shared target:

- `crates/corvid-cli/tests/a_connector_in_a_module_runs_alike_on_both_engines.rs`: a project whose module declares a connector and a public agent calling it runs under `corvid run` on the interpreter and with `--target native` (the test checks the build did not fall back to the interpreter); both print `200 <p>ok</p>` and send the loopback provider the same one request, `GET http://api.example.com/status HTTP/1.1`. `test result: ok. 1 passed` (546 s, most of it the native build).
- `crates/corvid-driver/tests/connectors_across_modules.rs`: the module's connector is in the program's IR and the runtime's specs; four clash cases give E0345 (two connectors, two operations, a module operation against a root tool, a module tool against a module operation); a module imported by two files is no clash. `test result: ok. 6 passed`. With the one line in `lower.rs` taken out, `a_modules_connector_is_in_the_program_that_runs` fails (`test result: FAILED. 5 passed; 1 failed`), so it holds the fix. The clash cases did not exist before this change.
- `corvid-driver --lib error_reference` (7 tests) after regenerating `docs/reference/errors.md` with `CORVID_UPDATE_SNAPSHOTS=1`, then again without it.
- Existing connector tests in `corvid-driver`: `connector_any_host` (8), `connector_modes` (12), `connector_responses` (4), `connector_json_bodies` (7), `connector_secret_names` (1), `connector_contract_sync` (2), `embeddings_across_modules` (4), `book_snippets_compile` (7): all pass.
- `cargo check --workspace --tests`: finished; its two warnings are in files this change does not touch.
- `corvid check` on the examples that declare connectors (`code_maintenance_agent`, `customer_support_agent`, `finance_operations_agent`, `personal_executive_agent`, `personal_knowledge_agent`, `orders_api`): no errors, no E0345.

## Not tested

- The native connector tests (`corvid-driver/tests/native_connectors.rs`, `corvid-cli/tests/native_connectors_run.rs`, the two-server route test) were not run here; CI runs them under `full-ci`.
- `connector_user_credentials` printed no result line in the local run and was not looked into.
- A module connector with `real` credentials (`secret(...)`) or in `replay` mode was not run; both read `ir.connectors`, which now holds it, but no test shows it.
- `corvid serve` and a built server with a module connector were not run.
