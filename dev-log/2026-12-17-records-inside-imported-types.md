# A record from an imported file keeps its identity inside another type

Issue #777. Found probing what stops a program that imports `std:ui` from
being built (#690), once `join` and lambdas are in.

**What was wrong, in two places.**

1. *Lowering renumbered a record only when it was the whole type.* Every
   file's declarations are merged into one numbering. An expression's type
   had its record moved into that numbering at the top only
   (`remap_struct_type`), so in an imported file `Field` was renumbered
   and the `Field` inside `List<Field>` was not. The list then named a
   record the merged program did not have. Native code refused `append`
   on it ("`append` on `List<struct>`"), where the same function in the
   program's own file was built. `std:ui`'s `record_state` and
   `browser_record` have this shape.
2. *Native code had two spellings of one record.* The importing file names
   an imported record `ImportedStruct`; the imported file names it
   `Struct`; both key one entry of `ir.types`. Each place that names a
   record had to name both. The one that picks how a list or an option
   frees its item (`typeinfo_data_for_refcounted_payload`) named only
   `Struct`, so `[lib.Field("a", 1)]` written in the importing file was
   freed and the records in it were not. This leak is on `main` today; it
   did not need `append`.

**What changed.**

- `crates/corvid-ir/src/lower.rs`: an expression's type, an assignment's
  root type and a called function value's signature have every record
  inside them renumbered (`remap_value_type`), keeping `Uncertain` where
  the checker put it. The walk now also goes inside `Response` and
  `Conflict`, which it left out. A JSON decode's target is read from the
  checker's own type, as before, so no id is moved twice.
- `crates/corvid-codegen-cl/src/imported_record.rs`, new: before any other
  pass, every `ImportedStruct` becomes the `Struct` it is in the merged
  program. Lowering, ownership and type info then read one spelling.
- `native_list_append` and `native_string_map` answer yes for an imported
  record, since by lowering it is a record like any other. The map
  refusal says "record" where it said "local record".

**Decisions.**

- *One spelling, not one more arm.* Adding `ImportedStruct` to the one
  function that leaked would have fixed the leak found and left every
  other `Type::Struct` match to be found the same way: by a leak, not a
  refusal. The pass follows the seven that already turn a compiler-known
  type into a record before ownership analysis.
- *The pass is native code's, not lowering's.* The interpreter and the
  checker's messages still use where a type was declared; only native
  code has no use for it.

**Tested.** `crates/corvid-driver/tests/records_inside_imported_types.rs`:
four two-file programs, each run on the interpreter and as a built binary,
comparing the answer, with the binary's allocations and releases counted
equal. All four failed before: three refused by name, and the fourth (a
written-out list and an option of imported records) built and leaked two
records. The fourth was also run with the new pass switched off, and
failed with `ALLOCS=4 RELEASES=2`.

**Not tested.** A program that imports `std:ui` end to end: it needs
`join` (#692) and lambdas (#776), which are not on `main` yet; on a local
merge of those two, this refusal was the next one, and what follows it is
not known. An entry agent that returns an imported record. A function
value whose signature names an imported record, called by a local name:
the renumbering is applied there and no test of its own holds it.
