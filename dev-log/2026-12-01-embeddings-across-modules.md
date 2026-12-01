### An embedding keeps its model across a module boundary

`Embedding<m>` in an imported module's signature was read with the importing file's names, where `m` is not declared, so it became unknown: a program could return a vector from `text-embedding-3-small`, made in one module, as an `Embedding<other>` of `text-embedding-3-large` in another, and it compiled. That is the silent mix the type exists to stop.

Fixed more strongly than resolving the name:
- **Embedding types compare by the model's identity,** its provider and id hashed, through `corvid_models::embedding_model_identity`, the one function the runtime's stored-vector identity also uses now (it had its own copy). Two modules may each call their model `text_small` and mean different ones; by name they would match, by identity they cannot. Two names for one provider model make interchangeable vectors, so they are one type.
- **An imported signature's `Embedding<m>` is the module's own model.** A local model folder imported inside another module is out of the importing file's sight: its type gets an identity of its own, kept apart from every other model rather than let through, and widening that is filed.

**Found and fixed:** a module's declared models never reached the runtime, so a module agent's `embed` failed at run time with "not registered". The IR now carries each module's models with its agents. A model is known by its name across the program, so two files declaring different models under one name are refused (`E0341`); the same declaration in two files is one model.

Also: four roadmap lines (E1, E3, E3b and E4's progress) still read as open though shipped; they now say what is done.

**Proof:** `crates/corvid-driver/tests/embeddings_across_modules.rs`: the mix through an import is refused naming both models; another name for the same provider model is accepted, in a return and a table column; conflicting and identical declarations; a module's model answers its agent's call.
