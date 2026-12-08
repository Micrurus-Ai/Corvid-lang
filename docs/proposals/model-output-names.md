# Naming a model's outputs on its import

Written 2026-12-03 by the Mac session. This widens Native model inference N6 ([proposal](native-model-inference.md#n6-in-detail-models-with-several-outputs), roadmap item 10). The change adds grammar, so frontend development gets this proposal before it is built.

## The problem

A model with several outputs returns `detector.Outputs`, a record with one field per output, named as the file names them. Exported models often have outputs whose names are not Corvid names: `onnx::Gemm_12` from a PyTorch export, `output.1`, `logits:0` from TensorFlow, or a keyword such as `type`. Today such a model is refused (`E0243`), and the only fix is to export the model again. The author often can't do that, because they did not train the model or no longer have the export script.

## The design

```corvid
import model "models/detector.onnx" as detector effects: local_inference:
    output "onnx::Gemm_12" as boxes
    output "output.1" as scores

agent detect(image: Tensor<Float32, [1, 3, 640, 640]>) -> Tensor<Float32, [n, 4]>:
    found = detector(image)
    return found.boxes
```

- **One line per output it renames: `output "<name in the file>" as <name>`.** The block follows the import's trailing `:`, as the signatures of an `import python` do, and `as` means here what it means on the import line above it: the name the program uses. A first-time reader sees which file output each field is.
- **Only the outputs that need it.** An output whose name is already a plain Corvid name keeps it with no line. One that is not, and has no line, is still `E0243`. The error now names the line to write: `name it on the import: output "onnx::Gemm_12" as <name>`.
- **A plain name may be renamed too** (`output "last_hidden_state" as hidden`). Readable field names are worth having, and this needs no second spelling.
- **Refused at check time, by name** (`E0243`):
  - a name the file does not have, listing the file's outputs;
  - two lines for one output;
  - two outputs given the same field name, or a new name that is the same as another output's plain name;
  - an `output` line on a model with one output, whose call returns the tensor itself, so there is no field to name;
  - an `output` line on a tokenizer, a language model, a speech model or an embedding model.
- **The trace keeps the file's names.** `model_call` and `model_result` record each output under the name in the file, so a trace stays tied to the model file rather than to the program's spelling. Renaming a field does not invalidate recorded traces. Replay and differential replay match outputs by the file's name and then hand them to the program under its names.
- **The contract and the SDKs see the program's names.** `detector.Outputs` has fields `boxes` and `scores`. The file's names stay a detail of the backend.

## Alternatives considered

- **Mangling the names automatically (`onnx__Gemm_12`).** It needs no grammar, but the program's names no longer say what the output is, two names can collide, and the mangling becomes a rule every reader has to learn. N6 rejected it for the same reasons.
- **One clause on the import line: `outputs: "onnx::Gemm_12" as boxes, "output.1" as scores`.** It saves a line for one rename but grows past a readable line length with three. It is also a second list syntax where the Python import already set the indented-block form.
- **Reading by the file's name: `found["onnx::Gemm_12"]`.** It needs no import change, but the result is untyped and a misspelling is found only at run time, which loses what N6's typed record gives.
- **A separate `model` declaration that holds the renames.** That is one more declaration kind, and the import would no longer say everything about the file in one place.

## Across the tiers

- **Backend:** every output of an exported model can be used, typed from the file, with no export script needed.
- **Frontend:** the contract's `detector.Outputs` carries readable field names, so a page or generated SDK never shows `onnx::Gemm_12`. Frontend parses the new block. Nothing else changes for it.
- **AI:** an assistant reaches the model only through a declared action. The action's result type uses the readable names, so the assistant sees typed fields rather than export artifacts.

## Slices

- [x] OM-1 (built 2026-12-08). The grammar (`output "<name>" as <name>` lines under a model import's `:`), the AST field, `docs/reference/grammar.md`, the checker rules and `E0243` messages above, the record typed with the program's names, the interpreter mapping file names to fields, the trace kept under the file's names, the reference (`docs/reference/local-models.md`), and tests: renaming a non-plain output end to end (run, trace, replay), each refusal, and a recorded trace that replays after a rename. As built: the checker computes the record's fields from the file and the lines in one function, `model_result_type`, which types both a call and `detector.Outputs`; a line that cannot name an output is refused at the line (`validate_model_output_names`). Both tiers take the field names from the call's record type, the interpreter from the call's result type and native code from the record's decode plan (`record_field_names`), so the renames have one source. The trace turned out to record outputs by position, in the file's order, so a rename can never affect a recorded run, a stronger guarantee than keeping the file's names. Tests: `model_outputs.rs` (a renamed output end to end with its replay, a run recorded before a rename replaying after it, a native build, and each refusal) and the parser's `parses_the_output_lines_under_a_model_import`.

## Not in scope

- Renaming a model's inputs. A call passes inputs in the file's order, so their names never reach the program.
- Native and WebAssembly calls of a local model, which are filed separately on the roadmap.
