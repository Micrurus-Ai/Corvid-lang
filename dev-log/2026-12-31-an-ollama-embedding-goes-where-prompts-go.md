# An Ollama embedding goes where prompts go

Readiness item 829. The address was read in three places: the prompt adapter, the search for a local model to suggest, and the embedder, which did not read the variable at all. They now share one function (`llm::ollama::base_url`). An empty `OLLAMA_BASE_URL` is as if it were not set; it was an address nothing can be sent to.

An embedder's address is also noted as every other address is, so a password in it is hidden in logs and traces.

Three examples and two runbooks told the reader to set `OLLAMA_HOST`, which Corvid does not read. They now say `OLLAMA_BASE_URL`.

**Tested.** On Linux: one program against a stand-in Ollama, on the interpreter and in native code; the build of 30 December asked localhost instead. The runtime's 16 search and 103 model tests, and the 3 of `corvid new`'s local model. **Not tested:** a real Ollama; `rag_search` with the variable set.
