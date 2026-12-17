# A built program checks `not_blank`

**What.** A field, table column or parameter declared `where not_blank` (alone or beside `len_between`) is now checked in a native build, where a record is built, a field is assigned and a call starts. Text that breaks it stops the program with the interpreter's sentence, for example `` `Ticket.subject` must be len_between(1, 80) and not_blank, but this value is "   " ``. Before this, a native build refused any program using the rule.

**How.** Native code already measured a text's length for `len_between`. For `not_blank` it measures the length the same way and calls one new runtime entry point, `corvid_text_is_blank`, which asks `corvid_ast::Refinement::admits_text`: the rule the interpreter asks. There is no second idea of white space, so a no-break space is blank on both tiers. The test holds this.

**Considered.** Checking blankness inline in generated code, byte by byte. That would be a second definition of white space, ASCII only, which would drift from the interpreter's Unicode `trim`. One call into the shared rule wins.

**Tested.** `text_that_is_not_blank.rs` (6 tests). The new `a_built_program_refuses_blank_text_as_the_interpreter_does` runs each program on the interpreter and as a built binary and compares them: kept text, blank text (spaces, a tab, a no-break and an em space), too-long text, `not_blank` alone on empty and space text, and a parameter. Each built binary that finishes frees everything it made. Also run:
- the runtime unit test for the entry point;
- codegen lib (69);
- native ability (57);
- the refinement, alias, calc and native-parameter refinement tests;
- `cargo check --workspace --all-targets`.

**Not tested.** A built server's route that decodes a `not_blank` input goes through the runtime decoder, which already held the rule. No new built-server test was added. A library build's held failure goes through the same handler as `len_between`, and no library test with `not_blank` was run.
