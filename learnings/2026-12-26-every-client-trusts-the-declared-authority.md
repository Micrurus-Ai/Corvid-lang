# Model providers and MCP servers trust the declared certificate authority too

The certificate authorities named in `[http] trust` now reach every HTTPS call a program makes, not only connectors:

```toml
[http]
trust = ["certs/company-ca.pem"]

[mcp.servers.company]
url = "https://mcp.corp.example/rpc"
```

- Model providers: Anthropic, OpenAI, Gemini, an OpenAI-compatible server (`CORVID_MODEL=openai-compat:https://models.corp.example/v1:company-model`), Ollama over HTTPS, batch requests and the `[models] unrecorded` model.
- Embedding models and the `[rag]` embedder; speech, image and transcription models.
- MCP servers over HTTP, and `corvid add mcp` / `corvid mcp regen` asking one for its tools.
- The collector a `traces:` block exports to.
- Signing in: the identity provider's discovery document, signing keys, and token and userinfo endpoints.

It runs on the interpreter and in a built program alike. A refused certificate from a model provider or MCP server is told in the same sentence a connector gives, with the `trust` line, and the address is shown without its query, so a key a provider takes there (Gemini's) is never printed. Before, a failed Gemini call printed its key in the error.

Not yet: `corvid act --remote`, the `corvid connectors` commands, `corvid trace-diff`'s narrative model, the shadow daemon and PostgreSQL connections do not read `trust`.
