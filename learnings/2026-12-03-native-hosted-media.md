# 2026-12-03: native builds speak and draw

`model.speak(text)` and `model.draw(prompt)` on a hosted model the program declares now run in a native build, answering `Bytes` as on the interpreter, with the same trace and replay. `transcribe` and `rerank` still run on the interpreter.
