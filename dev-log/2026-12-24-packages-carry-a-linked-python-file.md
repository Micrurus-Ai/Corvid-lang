# Packages carry a linked Python file

Found by the automated review of #1249, after it merged.

## What was wrong

A program may import a Python file that is a link to another file of the project (`python/crunch.py` leading to `python/real.py`). `corvid build --target web` and the generated Dockerfile took the file where the link leads, and not the name the program imports. The web build stopped with `E0330`, and an image could not run the import.

## What changed

Both names are packaged. The bundle needs the name the import uses, and where a link is kept as a link, it needs the file it leads to. The rule that a file must be inside the project is still held against where the link leads.

## Decision

- **Not refused.** A bundle refuses a link found under `src`, but the program checks and runs with this one, so refusing it only when it is packaged would be a surprise.

## Tested

- `a_web_bundle_carries_a_file_that_is_a_link`: builds, unpacks elsewhere and runs. It failed before the change with `E0330`.
- `a_linked_file_is_packaged_under_the_name_the_import_uses_and_its_own`: the list both packages use.
- The other seven tests of `a_program_imports_its_own_python_file`. On Windows, with an account that may make links.

## Not tested

- Building a Docker image.
