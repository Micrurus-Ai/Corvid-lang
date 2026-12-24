# A program imports its own Python file by path

[Proposal](../docs/proposals/a-programs-own-python-file.md). Part of issue 1235.

## What was wrong

A project's own Python file was found only when the person had set `PYTHONPATH` before starting `corvid`. Without it the first call failed at run time with a Python traceback, and `corvid check` said nothing.

## What changed

`import python "./python/crunch"` is a file, found from the folder of the Corvid file that names it. Any other string is an installed module, as before. A missing file is `E0330` at the import; a file outside the project is the new `E0344`. A web bundle and the generated Dockerfile carry the file.

## Decisions

- **The path code is the one Corvid imports use**, lifted so both call it.
- **The file is loaded by its path and nothing joins Python's search path**, so a project's `math.py` cannot replace Python's own.
- **The path is worked out after lowering**, in the one place that knows the file of each import and the project. Traces keep the path as the source writes it, so a recording holds no path of the machine that made it.
- **Replay alone goes on without the file.** Every other command needs it.
- **The plugin's version is 2.** An older plugin would have ignored the new field and looked for a module called `./python/crunch`; it is now refused by name.

## Found on the way

- A Corvid import may still leave the project: `import "../../elsewhere"` is not held to the rule `E0344` holds Python files to.
- On Windows, two of `native_ability`'s tests fail for a reason this change does not touch: a refusal names a module as `lib\helpers.cor`, and the tests expect `lib/helpers.cor`.

## Still narrow

- A Python file imported by path cannot import another file beside it. The error says what to do.
- `import python` runs on the interpreter only. A built program refuses it by name (B02 on the backend and AI roadmap).

## Tested

- `a_program_imports_its_own_python_file`: under `corvid run` and `corvid serve`; both recordings replay with the files deleted; two files of one name; no standing in for an installed module; the refusals; the web bundle, unpacked elsewhere and run.
- `the_image_carries_the_python_files_the_program_imports`: the Dockerfile's lines.

## Not tested

- Building the Docker image.
- macOS and Linux, until this change's own CI run.
