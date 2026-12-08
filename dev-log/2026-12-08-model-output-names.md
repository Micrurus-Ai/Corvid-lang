### A model's outputs are named on its import (OM-1)

A model whose outputs have names that are not Corvid names (`onnx::Gemm_12` from a PyTorch export, `output.1`, `logits:0`, a keyword) was refused (`E0243`), and the only fix was to export the model again. Its import can now name them, one line per output:

```corvid
import model "models/detector.onnx" as detector effects: local_inference:
    output "onnx::Gemm_12" as boxes
```

**How:**
- **Grammar:** the grammar (`model_output`, shared with frontend development, which had the proposal since 2026-12-03), the AST field `ImportDecl::model_outputs` and the parser, which follows the indented-block form of a Python import's signatures.
- **One function for the record:** the checker computes the `Outputs` record's fields from the file and the lines in `model_result_type`, which types both a call and `detector.Outputs`.
- **Refusals at the line:** a line that cannot name an output is refused there: a name the file does not have (listing the file's outputs), a second line for one output, a model with one output, or a model not called with tensors. Two outputs given one field name are refused where the record is typed.
- **Unnamed outputs:** an output that is not a plain name and has no line is still `E0243`, and the message now names the line to write.
- **Both tiers read the names from the record type.** The interpreter uses the call's result type. Native code uses the record's decode plan, through a new `typed_json::record_field_names`, so the runtime builds the record from the file's outputs in order under the program's names.

**Found:** the trace records a model's outputs by position, in the file's order, not by name. So a rename can never affect a recorded run, which is stronger than the proposal's plan to keep the file's names in the trace. A test now proves a run recorded before a rename replays after it.

**Across the tiers:** the contract and the SDKs show `boxes`, never `onnx::Gemm_12`. Frontend development needs to parse the new block; the grammar reference and its drift test carry it.

**Proof:**
- `model_outputs.rs`: a renamed output end to end with its replay, a run recorded before a rename replaying after it, a native build reading the renamed field, and each refusal;
- the parser's `parses_the_output_lines_under_a_model_import` and `an_output_line_is_written_output_name_as_name`;
- the grammar drift evidence for `model_output`.
