# An Ollama embedding goes where prompts go

## Fixed

- **An Ollama embedding model is called at `OLLAMA_BASE_URL`,** where prompts already were. It was always called at `http://localhost:11434`, so a program whose Ollama runs on another machine failed at its first embedding, or used another Ollama that happened to run here. **What to do:** if you set `OLLAMA_BASE_URL` for prompts, the embedding model must be on that server too (`ollama pull nomic-embed-text` there). For `rag_search`, `[rag] endpoint` still comes first.
