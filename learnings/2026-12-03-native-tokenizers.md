# 2026-12-03: native builds use tokenizers

A native build can now use a `tokenizer.json` the program imports: `tok.encode(text)`, `tok.decode(ids)` and `tok.count(text)` give the same results as on the interpreter. `corvid build` places the tokenizer beside the binary next to the program's models, and the binary checks at startup that it is the exact file it was compiled against.
