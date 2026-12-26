# A failed model call never prints its key

Found while making every client trust the declared certificate authority (#1431): Gemini takes its API key in the address's query (`?key=`), and reqwest's error text includes the whole address. So a Gemini call that could not connect printed the key in its error. That error goes to the person running the program, to logs, and into a trace's recorded failure. Split out of #1431 so it can land on its own.

## What changed

- `crates/corvid-runtime/src/http_redact.rs` (new) is the one place an outgoing address is made printable. `address_without_secrets` strips the query, fragment, user name and password. `redacted(error)` gives a reqwest error with that address. `printable_address(text)` does the same for a configured base address; text that is not an address is shown as `<address>`.
- Every model, embedding, speech, image, transcription, batch and MCP error that prints a reqwest error now prints `redacted(error)`. The two messages that name a configured server (OpenAI-compatible and Ollama) print `printable_address`.

## Every path that can print an address, and whether it can carry a key

Can carry a key or credentials in the address, so redacted and tested:

| Path | Why it can carry one | Test |
| --- | --- | --- |
| Gemini, call and stream: send failed (`llm/gemini.rs`) | the key is always in the query | `gemini_integration.rs::a_failed_send_does_not_print_the_key` |
| Gemini, reading a whole answer (`reading response body failed`) | same address, if reqwest names it | `an_answer_cut_off_while_read_does_not_print_the_key` (a guard: it passed before too, because reqwest 0.12 does not name the address in a body-read error today) |
| Every streamed answer (`llm/sse.rs`, `stream read failed`): Gemini, Anthropic, OpenAI, OpenAI-compatible, Ollama | same, if reqwest names it | `an_answer_cut_off_while_streaming_does_not_print_the_key` (a guard, as above) |
| OpenAI-compatible server: send failed (it also names the server) and an HTTP error naming the server (`llm/openai_compat.rs`) | the address is written by the developer in `CORVID_MODEL`, and a gateway may take a token in the query or a password before the host | `an_openai_compatible_servers_address_is_shown_without_its_secrets` |
| Ollama: send failed, which names `OLLAMA_BASE_URL` (`llm/ollama.rs`) | the address comes from the environment, written by an operator | `an_ollama_address_is_shown_without_its_secrets` |
| Ollama embedder (`rag/embedders.rs`) | its endpoint is configured | `an_ollama_embedders_address_is_shown_without_its_secrets` |
| MCP over HTTP: send failed, reading the answer (`mcp.rs`) | `[mcp.servers.<name>] url` is written by the developer and may hold a token | `an_mcp_servers_address_is_shown_without_its_secrets` |

The same function is used on these paths, which cannot carry a key today. Their addresses are Corvid's fixed provider addresses, and the key goes in a header. They are covered by the tests above, not by one of their own:

- Anthropic and OpenAI calls (`x-api-key` and `Authorization` headers).
- The OpenAI embedder.
- OpenAI and Anthropic batch requests.
- OpenAI speech, image and transcription.

Their base address changes only in tests (`with_base_url`).

Looked at and left, with the reason:

- **Connectors and `std.http`** (`http.rs`, `runtime/connector_stream.rs`). A connector's credential goes only in a header (`ConnectorAuthSpec` has bearer, header, basic and bearer-argument, and no query form). The checker refuses a `Secret` anywhere in a connector operation's signature, except the one `auth: bearer(token)` parameter, which also goes only in a header (`checker/secrets.rs`, `Boundary::ConnectorOperation`). A connector's address is recorded in its trace by design (`start_hop`), so its error repeats nothing the trace does not already hold.
- **The trace exporter** (`run_export.rs`). Already prints its errors `without_url()`, because the collector's address can carry credentials.
- **Signing in** (`sign_in/net.rs`, `jwt_verify/jwks.rs`, OIDC discovery). The client secret travels in the form body, and the token, userinfo, discovery and key addresses carry none.
- **A provider's error body** (`HTTP 4xx: <body>`). The body is what the provider wrote. No provider is known to echo the key there; it is not redacted.
- **An OpenAI-compatible model's name** (`openai-compat:<address>:<model>`). This is the model's name in traces and errors, as the developer wrote it. A credential belongs in `OPENAI_COMPAT_API_KEY`, not in that address. Stripping it from the name would change the trace's model identity, so it is not done here. A credential written into the name would still be printed wherever the model is named.

## Tested

In WSL (Ubuntu, shared target):

- `cargo test -p corvid-runtime --test a_failed_model_call_never_prints_its_key`: 6 passed. With the source change taken back out, 4 failed: OpenAI-compatible, Ollama, the Ollama embedder and MCP each printed the key or password. The 2 cut-off guards passed both ways.
- `cargo test -p corvid-runtime --test gemini_integration`: 3 passed. `a_failed_send_does_not_print_the_key` failed before the fix ("the error printed the key"). That was seen on #1431's branch, which carries the same change.
- `cargo test -p corvid-runtime --test openai_integration --test anthropic_integration`: 5 and 6 passed.
- `cargo test -p corvid-runtime --lib http_redact`: 1 passed. The rest of `--lib` was not run on this branch; the same files passed 1122 on #1431's branch.

## Not tested

- Windows and macOS: Linux only here.
- The rest of the workspace's tests; CI runs them with `full-ci`.
