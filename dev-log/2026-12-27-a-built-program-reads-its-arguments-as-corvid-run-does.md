# A built program reads its arguments as `corvid run` does (readiness 683)

**What was wrong.** Testers 1, 2 and 4 found that the two engines handled a program's command-line arguments differently.
- Too few arguments: the interpreter said "agent `main` expects 2 argument(s), got 1 from the CLI" and exited 1. A built program said "program expects 2 argument(s), got 1" and exited 2.
- Text for an `Int`: the interpreter named the parameter. A built program said `cannot parse argv[2] = "three" as Int`.
- Native code refused a `Decimal`, a time, a currency, a locale, `Bytes` and a choice argument at build time, saying "neither tier reads these types from the command line". The interpreter has read them since it adopted the request-text rule.

**The fix.**
- **One set of words.** They live in one module, `corvid_runtime::command_line_arguments`, which both engines call: `wrong_count` names each parameter, and `refused` names the parameter and gives the sentence a request's value of that type is told (`Why::message`). The interpreter's `RunError::NeedsArgs` (no arguments at all) now carries the parameter names and says the same sentence.
- **One rule.** A built program's generated `main` passes a table (the agent, each parameter and its text shape, from `text_shape`, the rule a path segment uses) to `corvid_entry_argument_count`. It then reads each argument with `corvid_entry_argument`, which runs `request_text_json` and decodes the result into the native value through the parameter's decode plan. That is the route runner's way of reading a path segment, and in effect the interpreter's way of reading an argument.
- **Native code's boundary check** accepts every parameter type with a text shape and a native decoder.
- **The old C helpers are gone**: `corvid_arity_mismatch`, `corvid_parse_i64`, `corvid_parse_f64` and `corvid_parse_bool` in `entry.c`, with their declarations.
- **Both engines** print `error: ` and the sentence, and exit with status 1.

**How the alternatives compared.**
- Keep the C helpers and change their words. That leaves a second reading of an `Int`, a `Float` and a `Bool` (the C one accepted `1` and `TRUE` for a `Bool`, and `inf` for a `Float`), which drifts from the interpreter's. It also does nothing for the types native code refused.
- Keep each engine's opening word (`error:` on the interpreter, `corvid:` in a binary) and match only the sentence. The output is shown to the same person for the same mistake, so one line for both is simpler to read and to test.

**What changes for users.** Recorded in `docs/releases/next-a-built-program-reads-its-arguments-as-corvid-run-does.md`:
- a wrong count exits 1, not 2;
- a `Bool` argument is `true` or `false`, so a built program no longer takes `1` or `TRUE`;
- the messages start with `error:`.

`corvid serve` is not involved.

**Tested.** `a_programs_arguments_are_read_alike_on_both_engines` runs nine sets of arguments through `corvid run --target interp`, `corvid run --target native` and the built binary, and compares the status, the output and the error output whole. The sets are none, too few, too many, text for an `Int`, `3.0` for an `Int`, a refused `Decimal`, an unknown choice, `1` for a `Bool`, and a good set. Before the change, a built program printed `corvid: program expects 2 argument(s), got 1` and exited 2, checked by hand on this branch's base. Unit tests of the two sentences. The rest of the commands are in the pull request.

**Not tested.** Windows: the binary's name is chosen for it, but no session here runs it.

## The value shown back

A refused argument is shown back by the rule a refused request's value uses: whole up to `LONGEST_VALUE_SHOWN` (200) characters, and past that only its length ("cannot be the 250 characters given"). An empty argument (`""`) was given, so it is said to be empty, not missing. A `Secret` parameter never reaches the sentence: both engines refuse one in `main`'s signature at compile time (E0105). Unit tests in `command_line_arguments` hold the singular and plural counts, no parameters given one, the empty argument and the long one.
