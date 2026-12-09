### A compiled program's arithmetic failure says what failed and on which line (market readiness, item 13)

**The gap.** Every arithmetic failure in a native binary printed "integer overflow, division by zero, or index out of bounds", with no line. The interpreter names the cause and points at the line. The message also listed a cause it never reported: a list index out of bounds has had its own message, from the list runtime, for some time.

**Fix.**

- **The cause.** Native code already had one place where arithmetic stops the program (`fail_if` in `corvid-codegen-cl/src/lowering/expr/overflow.rs`) and already numbered the kinds, for the library build. It now passes the kind to the handler. A division tells a zero divisor from the one overflowing division (the smallest `Int` divided by -1) when the program runs, as the interpreter does. The words are the interpreter's: "integer overflow", "division by zero", "modulo by zero".
- **The line.** A compiled program records where each line of its root file starts (`IrFile::line_starts`, set by the driver where it lowers from source text). The code generator turns the failing operation's span into a line and passes it too.
- **One table.** The handler is `corvid_runtime_fail(kind, line)` in the Rust runtime, beside `corvid_library_arithmetic_failed`, and both read one table of causes. The C handlers `corvid_runtime_overflow` and `corvid_float_out_of_int_range` are gone; a `Float` that cannot become an `Int` goes through the same handler and gets a line as well. The symbol was renamed, so a stale runtime library fails to link instead of being called with the wrong arguments.

```
corvid: runtime error: integer overflow, at line 5
```

**Found and fixed on the way.** The native ownership pass rebuilds the compiled program field by field, and it dropped `agent_sources`, the record of which agents came from an imported module. Nothing native read it until now, so nothing failed; the first run of this slice's test printed the cause with no line because the new line starts were dropped the same way. The pass carries both through.

**Narrowed.** The line is left out, and only the cause is printed, for an operation in an agent of an imported module or one the compiler lifted out of another, and for a program not compiled from source text: the recorded line starts are the root file's. The source file's name is not printed.

**Proof.** `crates/corvid-driver/tests/native_run_time_errors.rs`: one compiled program, four inputs, each stopping with its cause and line (overflow, division by zero, modulo by zero, and the overflowing division), and the interpreter giving the same cause for each input.

**Not checked.** A library build's held failures use the same table; their tests were not rerun locally. Windows and macOS are covered by CI only.

**Filed.** Line starts for each imported module, keyed by `IrFile::agent_sources`, so the line and the file name are given for every agent; item 12's refusal can use the same record.
