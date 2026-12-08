# 2026-12-08: name a model's outputs on its import

A model whose outputs have names that are not Corvid names, such as `onnx::Gemm_12` or `output.1`, no longer has to be exported again. Name them on the import:

```corvid
import model "models/detector.onnx" as detector effects: local_inference:
    output "onnx::Gemm_12" as boxes
```

The program, its contract and its SDKs then read `found.boxes`, on the interpreter and in native builds. Recorded runs stay replayable when a field is renamed.
