# A built program follows its project's `answers` line

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

A project whose `corvid.toml` says `answers = "recorded"` is now answered from its recordings by what `corvid build` makes, as it already was by `corvid run`, `corvid serve` and `corvid test`.

- `corvid build` places the project's `answers/` folder beside the binary, next to the `corvid.toml` it already placed there, and says so: `placed answers ... beside the binary`.
- The built program, or built server, answers from the `answers/` beside its `corvid.toml`, wherever it is started.
- `CORVID_ANSWERS=live` or `CORVID_ANSWERS=recorded` chooses by name, as it does for `corvid run`. `CORVID_RECORDED_ANSWERS_DIR` still names a different folder.
- A built library follows the `answers` line of the `corvid.toml` its host names with `CORVID_CONFIG`, and answers from the `answers/` beside that file.
- A built program started without its recordings refuses each question, naming the file it looked in. It never asks a live model instead.

## What to change

This changes what a built program does. Before, a built program of a recorded project asked the model its environment named (`CORVID_MODEL` and a provider's key), unless `CORVID_RECORDED_ANSWERS_DIR` was set. Now it answers from the recordings.

A library whose host names a recorded project's `corvid.toml` now answers from that project's recordings too.

If you deploy a recorded project's binary or library and want it to ask a live model, start it with `CORVID_ANSWERS=live`, or change the project to `answers = "live"` and build again. Ship `answers/` with the binary if you want it to answer from recordings.

## What did not change

A project that says `answers = "live"`, or has no `answers` line, builds exactly as before. `corvid run`, `corvid serve` and `corvid test` answer exactly as before.
