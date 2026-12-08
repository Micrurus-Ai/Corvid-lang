# 2026-12-08: native builds honor the backend corvid.toml chooses

A native binary now runs each model on the backend `corvid.toml` chooses for it, such as ONNX Runtime with CoreML or CUDA, instead of the program falling back to the interpreter. The binary reads the `corvid.toml` placed beside it, so an operator can point it at the machine's own ONNX Runtime library without rebuilding.

A choice the binary cannot honor stops it at startup with the same message `corvid check` gives. It never switches to another engine silently.
