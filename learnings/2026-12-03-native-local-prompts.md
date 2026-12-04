# 2026-12-03: native builds answer prompts from a local language model

A native build now answers prompts routed to a local GGUF model the program imports (`route: _ -> local_chat`), with the same answer as the interpreter. A model on the llama.cpp backend, chosen in `corvid.toml`, still runs on the interpreter, and `corvid run --target native` says so.
