# 2026-12-03: Each file's language models are its own

Two files of one program may now each import a GGUF model under the same name, such as `local_chat`. Each file's prompts are answered by the model that file imports. Before, the second import was a compile error (`E0339`).

Embedding models are still one name across the program, because their name is part of the `Embedding<minilm>` type every module shares.
