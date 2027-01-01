# A type from another file is used wherever one of this file is

Readiness items 1215, 1217 and 1221, found with 715 by checking small programs twice, with their types declared in the same file and imported. The checker refused the imported one in seven of the places tried, each time with a sentence that was not true ("its error type must be an enum, got `FetchError`", of an enum).

**Cause.** The same as 715, one stage earlier: the checker keeps two spellings of a declared type, and these places looked in the file's own declarations alone. `declared_type` already answers both, with the module, and `field_type_in` reads a field's type in the file that declares it. They now ask those: a connector's `on status`, `on failure`, `query` and `multipart`, a record written with its fields' names, its `..base`, and an adjudicator's answer.

**A field that does not fit** is in another file when its record is imported, so a `query` field is reported where the operation sends it.

**Left:** a method given with `extend` on an imported record (1219). It needs the method's effects and approvals counted in the caller's file, so it is a piece of its own.

**Tested.** On Linux, one program written with its types in its own file and imported, against a stand-in for the service it calls: `on status`, `on failure` with its reason, a `query` record, a record written with its fields' names and one filled from a base, on the interpreter and as a built program; a `multipart` record on the interpreter, since native code sends none yet, whoever declares it; a debate whose adjudicator answers with the record, run on both with a stand-in model. What is wrong in an imported type is still refused, in four ways. The checker's tests. **Not tested:** Windows and macOS, which CI runs.
