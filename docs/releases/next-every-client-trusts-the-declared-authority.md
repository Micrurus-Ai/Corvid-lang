# Model providers and MCP servers trust the declared certificate authority too

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What is new

The certificate authorities a project names in `corvid.toml` are now trusted by every HTTPS call its program makes, not only by connectors:

```toml
[http]
trust = ["certs/company-ca.pem"]

[mcp.servers.company]
url = "https://mcp.corp.example/rpc"
```

```sh
CORVID_MODEL=openai-compat:https://models.corp.example/v1:company-model corvid run src/main.cor
```

A company's own model gateway, MCP server, embedding service, speech, image or transcription service, trace collector and identity provider, signed by its own authority, are reached on the interpreter and in a built program alike. See [Trusting your company's certificate authority](../reference/stdlib/http.md#trusting-your-companys-certificate-authority).

## What changed

- A model provider or MCP server whose certificate is refused now says so in the same sentence a connector does, naming the address and the `trust` line, instead of "error sending request for url (…)".
- A failed send to Gemini no longer prints the address's query, which carried the API key.

## Who is affected

A program that calls a model, an MCP server or another service through a company's own authority. Before, those calls were refused even with the authority named; now they succeed. A program that matched the old error text for a failed model or MCP call sees the new one.

## What to do

Nothing, if the authority is already named in `[http] trust`. `corvid act --remote`, the `corvid connectors` commands, `corvid trace-diff`'s narrative model and PostgreSQL connections do not read `trust` yet.
