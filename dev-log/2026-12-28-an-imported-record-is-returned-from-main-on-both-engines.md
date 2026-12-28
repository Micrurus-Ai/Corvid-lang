# An imported record is returned from `main` on both engines

Readiness 719.

## What was wrong

A built program whose `main` returned a record declared in another file was refused with "`ImportedStruct` requires the cross-file native layout work tracked separately as the lang-cor-imports-basic driver-integration slice; declare a file-local struct alias and convert internally for now". The interpreter ran the same program. The item asked for the message to be said plainly; the stronger fix was to remove the refusal.

## What changed

The work the message waited for was already done: `imported_record::represent_imported_records_as_records` rewrites every imported record as the record it is in the merged program before lowering, so native code lays one out, prints it and frees it as a record declared here. Only the check at the edge of `main` (`lowering/entry.rs`, `check_entry_boundary_type`) still matched the imported spelling, because `corvid run` asks it on the program before that rewrite, to decide whether to fall back to the interpreter. That check now reads an imported record as the record it names, so a return prints as JSON and a parameter is told what a parameter of a record declared here is told.

A `List`, `Option` or imported choice was never refused at the edge; they are in the test so the four shapes stay together.

## Three tiers

Nothing new for the interface or an assistant: this is a program running the same way in both places. A record shared between files is what a larger application does, so a built program no longer has to declare a copy of it in the root file.

## Tested

- `an_imported_record_returned_from_main_prints_alike_on_both_engines` (new, `corvid-cli`): `main` returns an imported record, a list of them, an option of one and an imported choice, on the interpreter and natively, and both print the same line. It fails before the change with the refusal above.
- `an_imported_record_crosses_the_entry_boundary_as_a_local_one_does` (`corvid-codegen-cl` lib, replacing the test that held the refusal).
- `cargo test -p corvid-codegen-cl --lib`.

Not tested: a parameter of an imported record from the command line; it is refused as a local record's is, on native code only, which is the existing narrowing for every record parameter.
