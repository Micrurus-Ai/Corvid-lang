# An action that takes a file is warned about

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**`corvid check` warns about an action whose input holds an `Upload`** (`W0705`). No server hands an action a file yet, so every call from a form, a client or an assistant was refused, and nothing said so before. Take the file in a route, with `body Upload<Format>` under `@upload(max_mb: N)`. The route may call the action with it.

**What to do:** nothing, if only your own program calls the action. It is a warning, and the program compiles as before.
