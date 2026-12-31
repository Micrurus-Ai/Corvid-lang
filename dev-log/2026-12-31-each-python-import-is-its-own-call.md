# Each Python import is its own call

## What it is

Three faults in `import python`, found by the automated reviews of #1413, #1437 and #1439 and confirmed here.

1. **Two imports that read alike could run each other's function.** A call was known by its module and function as the source writes them. `./helper` in two folders is two files under one name, and the program ran one file for both. The same held for one module declared twice with different return types or effects. No error was shown.
2. **A module under nested folders with no `__init__.py` stopped the program at its start.** `google.cloud` packages are laid out so. The start check failed with `KeyError: 'vendor_ns'`, although Python imports such a module.
3. **A built program did not check a module it never calls.** `corvid run` refused to start without the module. The built program ran, although `corvid build` had said it would refuse.

## Decisions

- **Only declarations that differ get a longer name.** `python:./helper.total` becomes `python:./helper.total as helper in lib/second.cor`. Every other call keeps its name, so its recordings still replay. Two files that import the same module alike still share one name.
- **"Differ" is asked of the call itself.** The driver compares what the runtime would run: the file, the effects, how the answer is read. It uses the runtime's own projection, not a second copy of the rule.
- **The program is lowered again when names clash.** Which file an import names is known only after lowering, and a name is also in every call and every `approve`. Lowering again reaches all of them. It happens only for a program with a clash.
- **A clash that gets past the driver stops loudly.** The runtime's table of calls refuses two different calls under one name, instead of keeping the last.
- **The start check gathers a package's folders itself,** by asking each folder's finder, as Python does. Asking Python for the list needs the parent package imported, and the check runs no code.

Alternative considered: always name the file in the call. It is simpler, and every existing recording of a program that calls Python would stop replaying.

- **A built program that imports Python always starts its runtime,** which is where the check is made. The cost is the runtime's start in a program that imports Python and never calls it. Leaving the unused import out of the check on both engines was the other way; an import would then be checked or not depending on the code below it.

## Tested

On Windows:

- `each_python_import_is_its_own_call.rs`, new: two folders, one module declared twice, one declared alike in two files, a replay, and a module two folders deep, on `corvid run` and as a built binary. Both tests fail on the code before.
- `parity/python_calls.rs`: a missing module that nothing calls, in the same words on both engines. It fails on the code before.
- The other two test files for Python imports, which cover `corvid serve` and a built server.
- By hand: two files that each ask before paying. The approval shown to a person now names the file that asks.
- The workspace check, the tests of the crates changed, the corpus and the launch check.

## Not tested

- A real `google.cloud` package. The test uses folders laid out the same way.
- A package inside a zip file.
- Two clashing imports on a server. Both servers take the same lowered program.
- `gc_verify`, `typeinfo_tracer`, `cycle_collector` and `weak` in `corvid-runtime`, which do not link on Windows. The change does not touch what they test.
- Five tests fail on this Windows machine, and fail the same way on `main` without the change: three that time calls waiting at once (`fan_out`, `outages` and `parallel` in the parity tests); `a_library_without_its_declaring_function_refuses_its_first_call_by_name`, a fault in the test that Mac has fixed in #1698; and `a_tool_or_prompt_argument_outside_its_refinement_inside_a_library_returns_a_runtime_error`, whose cause is not known.
- Linux, until the pull request's own run.
