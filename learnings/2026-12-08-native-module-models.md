# 2026-12-08: a model an imported module imports runs in a native build

A program whose module imports a model now compiles natively instead of running on the interpreter. `corvid build` places the model beside the binary under the module's directory, so a module `lib/scoring.cor` importing `models/minilm.onnx` has it at `lib/models/minilm.onnx`. The binary holds no path of the machine it was built on.

A module outside the program's directory is refused for native builds, naming the reason.
