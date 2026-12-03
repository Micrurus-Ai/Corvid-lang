# 2026-12-03: native builds hold tensors

A program that builds and uses tensors (`Tensor.float32(...)` and the other constructors, `shape()`, `to_list()`, `==`, tensors in records and lists, and a printed or JSON result) now runs natively, giving the same answers and the same error messages as the interpreter. A program that calls a local model still runs on the interpreter: native model calls are the next step.
