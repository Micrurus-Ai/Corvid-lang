# 2026-12-03: A model folder a module imports keeps its identity across the import

**What changed (launch track item 12, embedding types).**
- **The problem:** an `Embedding<m>` in an imported module's signature, where `m` is a local model folder the module imports, was typed in the importing file without the folder. The importing file had not opened it, so the type got a placeholder identity of its own. The same folder imported again in the main file under another name then made vectors of a different type, and a correct program was refused.
- **The fix:**
  - the driver now opens every imported module's model folders before checking any file (`open_module_models`);
  - each checker reads a module's folders through `ModelTable::imported_by`, so the type carries the folder's identity wherever the signature is read;
  - the folders are opened once, and each module's own check reuses the same opened table, so nothing is read twice.
- **Still refused:** a folder that fails to open keeps a placeholder identity of its own, and its error is reported with the module, so its vectors still never pass as another model's.
- **Test:** `a_folder_imported_in_a_module_keeps_its_identity_in_the_file_that_imports_it` checks that the same folder under another name is accepted, and that another folder's vectors are refused, naming both.

**Three tiers.**
- **Backend:** a library module can own the embedding model, and every file that uses it gets the real type.
- **Frontend:** nothing changes.
- **AI:** retrieval code can be split into modules without losing the guarantee that vectors from different models never mix.
