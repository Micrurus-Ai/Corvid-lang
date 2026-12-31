# An Ollama embedding goes where prompts go

`OLLAMA_BASE_URL` names the Ollama for prompts and for embedding models, on both engines. Without it, both use `http://localhost:11434`. `[rag] endpoint` in `corvid.toml` names another for `rag_search` alone.
