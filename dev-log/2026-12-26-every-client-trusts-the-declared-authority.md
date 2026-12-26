# Model providers and MCP servers trust the declared certificate authority too

#1421 made connectors trust the authorities `[http] trust` names. Every other HTTPS client the runtime made (model providers, MCP over HTTP, embedders, speech, image and transcription calls, the trace exporter, signing in) built its own `reqwest` client with the built-in roots only, so a company's own model gateway or MCP server was refused with the authority declared. [Proposal, second slice](../docs/proposals/a-program-trusts-its-companys-certificate-authority.md#every-call-trusts-it-second-slice-2026-12-26).

## Every client site found, and where it goes now

In `crates/corvid-runtime/src`, each now begins at `HttpTrust::client_builder` (async) or `HttpTrust::blocking_client_builder` (blocking), in `http_trust.rs`:

| Site | How the declared trust reaches it |
| --- | --- |
| `http.rs` `HttpClient::trusting` / `Default` (connectors, `std.http`) | `RuntimeBuilder::build`, as since #1421 |
| `llm/anthropic.rs`, `llm/openai.rs`, `llm/gemini.rs`, `llm/ollama.rs`, `llm/openai_compat.rs` | `LlmAdapter::trusting`, called on every registered adapter by `LlmRegistry::trust_all` in `RuntimeBuilder::build`; batch requests use the adapter's client |
| `llm/recorded.rs` (`[models] unrecorded`), `llm/declared_model.rs` | delegate `trusting` to the adapter they forward to |
| `mcp.rs` (MCP over HTTP; `Default` no longer derives a bare client) | `McpRuntime::trusting` in `RuntimeBuilder::build`; `corvid add mcp` / `mcp regen` pass the project's trust |
| `rag/embedders.rs` (OpenAI, Ollama) | `RagEmbedder::trusting` on the `[rag]` embedder in `build`; declared embedding models from `Runtime::http_trust` |
| `runtime/image_generation.rs`, `runtime/speech_synthesis.rs`, `runtime/transcription_calls.rs` | made when the program registers the model, from `Runtime::http_trust` (new field) |
| `otel_export.rs` (trace exporter) | `RunExporter::from_endpoint_env(.., trust)`: `corvid serve` loads the project's, a built program the carried one |
| `jwt_verify/jwks.rs`, `sign_in/net.rs`, `sign_in/context.rs` (OIDC discovery) | `AuthContext::from_identity(.., trust)`: `corvid serve` loads the project's, a built server the carried one |

Outside a program's runtime, still making their own (listed with why in the scan test, filed on the backend roadmap): `corvid-cli/src/act_remote.rs`, `corvid-connector-runtime` (`real_client.rs`, `oauth2_refresh.rs`, and the GitHub/Gmail/Slack unit tests), `corvid-shadow-daemon/src/exports/otel.rs`, and `corvid trace-diff`'s narrative model (built through `with_providers_from_env` without a trust).

## Built programs

A built program builds its runtime through `RuntimeBuilder` (`ffi_bridge/tokio_handle.rs`), which carried `http_trust` since #1421, so models, the embedder and MCP trust it through `build` with no change there. Two small changes in `ffi_bridge` (the native session's area), both passing the trust already loaded:

- `tokio_handle.rs`: `build_corvid_runtime` and `build_embedded_corvid_runtime` read the trust before the tracer and pass it to `build_tracer_from_env_or_default(&trust)`, which hands it to the trace exporter; `carried_http_trust` became `pub(super)`.
- `route_runner_exports.rs::sign_in_context`: passes `carried_http_trust(carried_config())` to `AuthContext::from_identity`.

## Found and fixed on the way

- **Gemini's key was printed in a failed send's error.** Split out as #1434 (`http_redact`, every model, embedding and MCP error path), merged into this branch; `http_trust::refused_or` gives the refusal sentence or the redacted error. Gemini takes its key in the address's query, and reqwest's error text includes the address. `http_trust::send_failure` now shows the address without query or credentials. Test: `crates/corvid-runtime/tests/gemini_integration.rs::a_failed_send_does_not_print_the_key`, seen failing before the fix ("the error printed the key") and passing after.
- **A model provider's or MCP server's refused certificate said "error sending request for url".** It now gives the same sentence as a connector's (`http_trust::refused_send`).

## Decisions

- **Copies made at build time, not a process-wide trust.** See the proposal: a global could not differ between two runtimes in one process, and the order a runner gives the builder its parts in no longer matters.
- **No rebuild when nothing is named.** `build` makes the copies only when `trust` names an authority; otherwise each client already has the built-in roots.
- **One constructor held by a test.** `crates/corvid-runtime/tests/every_https_client_begins_with_the_declared_trust.rs` reads every `crates/*/src` file and fails on `Client::builder()`, `Client::new()`, `Client::default()`, `ClientBuilder::new()` or `reqwest::get(` outside `http_trust.rs` and the listed files, and on a listed file that no longer begins one.
- **#1421's HTTPS harness moved to `crates/corvid-cli/tests/company_authority/mod.rs`** so both tests share one copy; it now answers several names and reads the request body.

## Tested

In WSL (Ubuntu, shared target):

- `cargo test -p corvid-cli --test model_providers_and_mcp_servers_trust_the_declared_authority`: 3 passed (an OpenAI-compatible model gateway signed by the test's authority answers on the interpreter and as a built program when the authority is declared; is refused alike, in the same sentence, with nothing sent, when it is not; an MCP server over HTTP answers when declared and gives the program the same refusal on both engines when not). With `RuntimeBuilder::build`'s trust step turned off, the two "declared" tests failed (the model and the MCP server were refused with the authority declared) and the "not declared" test passed, as it should.
- `cargo test -p corvid-cli --test a_program_trusts_its_companys_certificate_authority`: 5 passed, on the shared harness.
- `cargo test -p corvid-runtime --test every_https_client_begins_with_the_declared_trust`: 2 passed. On `main` it would list every site in the table above.
- `cargo test -p corvid-runtime --test gemini_integration`: 3 passed; `a_failed_send_does_not_print_the_key` failed with the old message ("the error printed the key").
- `cargo test -p corvid-runtime --test openai_integration --test anthropic_integration`: 5 and 6 passed.
- `cargo test -p corvid-runtime --lib`: 1122 passed, 2 ignored.
- `cargo check -p corvid-runtime -p corvid-cli --tests`: clean.

## Not tested

- Over HTTPS with a company authority: Anthropic, OpenAI, Gemini, Ollama, embedders, speech, image, transcription, the trace exporter and signing in. They share the constructor (held by the scan test) and the build-time copy, but no test serves one of them over HTTPS.
- `corvid serve` and a built server (`--target=server`) signing in or exporting traces with a declared authority.
- `corvid add mcp` against an HTTPS MCP server.
- The rest of the workspace's tests (corvid-driver, corvid-vm, the other corvid-cli tests); CI runs them with `full-ci`.
- Windows and macOS: Linux only here.
