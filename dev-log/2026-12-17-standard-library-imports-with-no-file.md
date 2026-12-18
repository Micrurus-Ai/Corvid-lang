### A program with no file imports the standard library

**Why.** Market readiness item 80. Through the compiler's library entry points that take a string, a program importing `std:ui` was refused with "qualified type `ui.View` requires cross-file resolution, which is not yet implemented". Imports are implemented; those entry points simply never ran the module loader, because it was written to start from a file.

**What changed.**
- `corvid-driver/src/modules.rs`: a root source with no file is an import target of its own (`ImportTarget::NoFile`), reached through the empty path `no_file()`. An empty path has no folder, so no `corvid.toml` or `Corvid.lock` is looked for beside it. Its `std:` imports go through the same `standard_target` every file-based compile uses, reading `BUNDLED_STD`; nothing is copied. A relative or package import from it is the new `ModuleLoadError::ImportNeedsAFile`, shown as E0343.
- `pipeline/compile.rs` and `pipeline/ir.rs`: `compile_with_config` and `compile_to_ir_with_config` hand a program that imports Corvid modules to the file pipeline at `no_file()`. A program with no Corvid imports takes the same path as before.
- `pipeline/model_imports.rs`: a model import in a source with no file is refused by name (E0339) instead of being read from whatever folder the compiler runs in.
- `pipeline/mod.rs`: one new match arm for E0343, and `has_corvid_imports` made visible to its sibling modules. Kept small, since open PR #830 also changes this file.
- `corvid-types`: `CorvidImportNotYetResolved` is now `ImportsNotLoaded`, keeping code E0303. It fires only when the checker is called on one file without its modules, and now says exactly that, with no "not yet implemented" and no internal task name.

**Alternatives.** A message-only fix (say a path is needed) was rejected: a `std:` import never needed a path, so refusing it would be a narrowing with no reason. Resolving relative imports against the current folder was rejected: it would read a file the author never named.

**Three tiers.** The interface side benefits most: a playground or tool that checks a page's source as a string can now use `std:ui`. Backend and assistant access are unchanged.

**Still open.** `compile_to_abi_with_config`, `effect_diff` and `meta_verify` also check a string without loading imports; they now give the plain E0303 message, but do not yet read `std:` imports. A failed import still adds "no import alias `x` in scope" (E0304) beside the load error, for files and strings alike.

**Proof.** `crates/corvid-driver/tests/imports_with_no_file.rs`: `a_standard_library_import_compiles_with_no_file` and `a_relative_import_with_no_file_says_the_program_needs_its_file`. `corvid-types`: `a_qualified_type_checked_without_its_imports_says_they_were_not_loaded`.
