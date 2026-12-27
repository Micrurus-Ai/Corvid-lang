# An error names a renamed import as the file wrote it

Market-readiness item 537, found with 521 (#1395).

## What was there

With `import "./jobs" use nightly as overnight`, a call or a schedule of `overnight` with the wrong number of arguments was told "wrong number of arguments to `nightly`". The reader's file never writes `nightly`. Checking the other diagnostics at a call site found the same weakness in each one that names the callee:

- a wrong argument type (`E0208`, "type mismatch in argument 1 to `nightly`");
- a dangerous tool called without `approve` (`E0101`, "dangerous tool `wipe` ...") and its trust-tier form;
- a tainted argument to a dangerous tool, and a call chosen by a branch on untrusted content;
- a call of a retired declaration (`W0210`);
- an imported type built with the wrong number of fields, or a wrong field type.

The cause: `check_imported_use_call` (`crates/corvid-types/src/checker/import_call.rs`) knew the written name, then passed only the module's name (`target.export.name`) to `check_imported_decl_call`, which used it both for what the call means and for every message.

## What changed

- `check_imported_decl_call` takes the written name beside the module's name. Messages use the written name; what the call means still goes by the module's name: the approval label a dangerous tool needs (the label the running program checks), and the name of an imported type.
- `check_external_call_written_as` (`checker/call.rs`) is the tool check with the two names apart; `check_external_call` calls it with one name for both, so there is still one tool check.
- `TypeError` and `TypeWarning` carry `stands_for`, a sentence that leads the hint: "`overnight` is the agent `nightly` from `./jobs`". The module is named as the import line wrote it. After a renamed call is checked, each diagnostic of that call that names the written name gets the sentence. A call inside its arguments keeps its own wording.
- The word for a declaration (`calc` for a function, else `DeclKind::label`) is `import_call::decl_word`, used by this sentence and by `E0284`'s, which had its own copy.
- The code of every diagnostic is unchanged.

## Decisions

- **The message names what was written; the hint says what it stands for.** The headline stays the shape every diagnostic of its code has, and the reader sees first the name they can find. Putting the explanation into every message template would have touched dozens of constructions for one case.
- **The approval label stays the tool's own name.** `approve Wipe(...)` is what the runtime checks for a `wipe` call, whatever the file calls it. Changing the label would be a change to what a correct program does. The hint now explains why it says `Wipe`.
- **A call written with the module's name keeps its message**, word for word.

## Tested

- New `crates/corvid-driver/tests/a_renamed_import_is_named_as_written.rs`: a call and a schedule of a renamed agent with the wrong number of arguments, a wrong argument type, a renamed dangerous tool without `approve`, the plain `use nightly` case (message unchanged), and a call inside a renamed call's arguments (wording unchanged).
- `a_scheduled_imported_agent_is_known_everywhere.rs` held the old wording (`nightly`) and now holds `overnight`.
- Before the fix, with a `corvid` binary built before this change: `corvid check` printed "wrong number of arguments to `nightly`" for both the call and the schedule, and `nightly`/`wipe` in the other messages. After: `overnight` and `erase`, with the hint sentence. `approve Wipe("r2")` before `erase("r2")` checks. The new test file was not itself run against the old code.
- Results of the test runs are in the pull request.

## Not tested

- Native code: nothing here changes what a program does, only checker messages.
- The editor's display of the hint was not looked at; it reads the same `hint()`.
