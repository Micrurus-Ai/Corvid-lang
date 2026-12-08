### A model an imported module imports runs natively (NL-6)

A program that kept its model code in a module ran on the interpreter: native code called only the models the program's own file imports, and refused the rest by name. It now compiles natively.

**The key.** A model is found by its alias and the module that imports it, but the module's resolved path is absolute on the build machine. Compiling it into the binary would break reproducible builds and expose the builder's file system.
- The driver now records the program's root directory on `IrFile::root_dir`.
- `corvid_ir::module_key` gives the module's path from that root (`lib/scoring.cor`).
- `corvid_ir::native_model_place` gives each model's key and placed path.
- The embedded model list, each compiled call (a new `model_module_key` in lowering) and `corvid build`'s placement all read those paths from that one function.

**Placement.** A module's model path is relative to its own file, so it is placed under the module's directory from the root, normalized lexically: `lib/../models/a.onnx` is `models/a.onnx`. A path that would climb above the program's directory has no place, nor has a module outside it, so `native_ability` refuses such a program by name rather than build a binary that fails at startup.

**Design choices:** recorded in the proposal: a relative key, rather than embedding the absolute path or numbering the modules, and placement under the module's directory, rather than flat beside the binary. Two modules may each import a different file under one alias.

**On the way:**
- `native_model_imports_json`'s comment had grown by restating itself three times; it is one sentence now.
- The ownership pass now carries the new `root_dir` through when it rebuilds the IR.

**Proof:**
- `a_model_an_imported_module_imports_runs_natively`: two modules import different files as `scorer`, each is placed and found, the binary answers `[14.0,26.0,2.0,5.0]`, and its bytes hold no path of the build machine.
- `a_model_a_module_outside_the_program_imports_is_refused_natively`.
- `native_model_place`'s unit tests.
