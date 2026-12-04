# 2026-12-03: native builds call models with several outputs

A native build can now call an ONNX model with several outputs. The call returns its `Outputs` record (for example `detector.Outputs`), and its fields, `to_json()` and use as a function argument behave as on the interpreter. A native run's model call is traced, and replaying that trace natively gives the same answer.
