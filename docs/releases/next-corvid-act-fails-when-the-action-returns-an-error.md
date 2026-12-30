# `corvid act` fails when the action returns an error

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What a correct program sees

**`corvid act` exits 1 when the action returns its declared error.** The owner approved this on 2026-12-30. It exited 0, so a script went on as if the work had been done, where the server answers the same call `400`, `409` or `422`.

- The error is still printed as JSON on standard output, and now also in words on standard error: "error: the action returned an error: No such shift."
- A field the program refused with `Type.field.check` is told as a refused flag is, on standard error: "error: `--name`: Write text of 2 to 60 characters."

**What to do:** a script that runs `corvid act` and reads the error itself must now expect exit code 1, for example with `|| true` in a shell that stops on errors.
