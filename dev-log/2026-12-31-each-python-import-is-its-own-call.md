# Each Python import is its own call

## What it is

Two faults in `import python`, found by the automated reviews of #1413 and confirmed here.

1. **Two imports that read alike could run each other's function.** A call was known by its module and function as the source writes them. `./helper` in two folders is two files under one name, and the program ran one file for both. The same held for one module declared twice with different return types or effects. No error was shown.
2. **A module under nested folders with no `__init__.py` stopped the program at its start.** `google.cloud` packages are laid out so. The start check failed with `KeyError: 'vendor_ns'`, although Python imports such a module.

## Decisions

- **Only declarations that differ get a longer name.** `python:./helper.total` becomes `python:./helper.total as helper in lib/second.cor`. Every other call keeps its name, so its recordings still replay. Two files that import the same module alike still share one name.
- **"Differ" is asked of the call itself.** The driver compares what the runtime would run: the file, the effects, how the answer is read. It uses the runtime's own projection, not a second copy of the rule. The file is compared as the import names it, and not where a link leads: a replay goes on without the file, and would have named the calls differently from the recording. The review of #1716 found this one.
- **The program is lowered again when names clash.** Which file an import names is known only after lowering, and a name is also in every call and every `approve`. Lowering again reaches all of them. It happens only for a program with a clash.
- **A clash that gets past the driver stops loudly.** The runtime's table of calls refuses two different calls under one name, instead of keeping the last.
- **The start check gathers a package's folders itself,** by asking each folder's finder, as Python does. Asking Python for the list needs the parent package imported, and the check runs no code.
- **A trace an earlier release recorded is refused by name.** It has one name for two calls, so it cannot say which ran. The replay says that, and to record it again. Desktop asked for this: a plain divergence would send a person looking for a fault in their program.
- **A job or a held request that made such a call stops.** Its record has the shared name, so it cannot be served, and the call may have paid for something, so it is not made again. The refusal names the call and says what to do.

Alternative considered: always name the file in the call. It is simpler, and every existing recording of a program that calls Python would stop replaying.

## Tested

On Windows:

- `each_python_import_is_its_own_call.rs`, new: two folders, one module declared twice, one declared alike in two files, a replay, a trace as an earlier release recorded it, two folders that share a file by a link, and a module two folders deep, on `corvid run` and as a built binary. The two-folder test and the nested-folder test fail on `main`. The link test fails without its own fix, which the review of #1716 asked for.
- `job_journal.rs`: a job and a held request whose record has the shared name.
- The other two test files for Python imports, which cover `corvid serve` and a built server.
- By hand: two files that each ask before paying. The approval shown to a person now names the file that asks.
- The workspace check, the tests of the crates changed, the corpus and the launch check.

## Not tested

- A real `google.cloud` package. The test uses folders laid out the same way.
- A package inside a zip file.
- Two clashing imports on a server. Both servers take the same lowered program.
- A real change of release with a job partway. The tests give the journal and the record the name an earlier release wrote.
- `gc_verify`, `typeinfo_tracer`, `cycle_collector` and `weak` in `corvid-runtime`, which do not link on Windows. The change does not touch what they test.
- Five tests fail on this Windows machine, and fail the same way on `main` without the change: three that time calls waiting at once (`fan_out`, `outages` and `parallel` in the parity tests), because the first launch of a new program takes about 2.6 seconds here; `a_library_without_its_declaring_function_refuses_its_first_call_by_name`, a fault in the test that Mac has fixed in #1698; and `a_tool_or_prompt_argument_outside_its_refinement_inside_a_library_returns_a_runtime_error`, whose cause is not known.
- Linux, until the pull request's own run.
