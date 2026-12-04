### Editor completion for declared models

The language server resolves the receiver in the open document and uses the same list of a model's methods as the checker (`ModelDecl::declared_methods` in `corvid-ast`), so the editor never suggests a method the compiler would refuse. A prompt-routing model with no declared methods has an empty completion list after the dot. Prefix completion preserves the existing module-member behavior.

**Decision:** the list lives once, in `corvid-ast`, and both the checker's diagnostics and the editor's suggestions read it. Before, the checker held its own copy, and the editor would have needed a second.

**Proof:** the completion tests cover an empty and a partial member name, a model with several capabilities, and `transcribes: false`, which offers no `transcribe`.

Built 2026-12-01 by frontend development (#71). It was finished on 2026-12-04 by the backend and AI session at the owner's request: merged with `main`, with this entry and its learnings entry moved out of the archived single files into their own.
