# A failed model call never prints its key

This page is the record the next release's notes copy under "what changed". It is not a release's notes by itself.

## What changed

A model, embedding, speech, image, transcription or MCP call that fails shows the address it was sent to without its query, fragment, user name or password. This covers a send that cannot connect, an answer cut off while read or streamed, and an HTTP error naming the server.

Before, a Gemini call that could not connect printed its API key, which Gemini takes in the address's query. That happened in the run's output, in logs and in the trace. An OpenAI-compatible server, Ollama or MCP address written with a token or password showed it in the same way.

## Who is affected

Anyone who used Gemini, or wrote a credential into a model, Ollama or MCP address. If an earlier error, log or trace of yours shows a key, treat that key as leaked and revoke it.

## What to do

Nothing for new runs. Put an OpenAI-compatible server's key in `OPENAI_COMPAT_API_KEY`, not in the address in `CORVID_MODEL`. The address is part of the model's name and is still printed wherever the model is named.
