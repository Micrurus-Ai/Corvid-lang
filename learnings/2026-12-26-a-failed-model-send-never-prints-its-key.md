# A failed model call never prints its key

Some model calls carry a secret in the address they are sent to. Gemini takes its key in the address's query. An OpenAI-compatible server, `OLLAMA_BASE_URL` or an MCP server's `url` may carry a token in the query or a password before the host.

When such a call fails, the error no longer shows any of that. A send that cannot connect, an answer cut off while it is read or streamed, and an HTTP error naming the server all show the address without its query, fragment, user name or password:

```text
HTTP send failed (server `https://models.corp.example/v1`): error sending request for url (https://models.corp.example/v1/chat/completions)
```

This holds wherever the error goes: what the run prints, a log, and the failure a trace records. Before, a Gemini call that could not connect printed its key.

Not covered: an OpenAI-compatible model's name. A credential written into the address in `CORVID_MODEL=openai-compat:<address>:<model>` is still printed wherever the model is named. Put the key in `OPENAI_COMPAT_API_KEY`.
