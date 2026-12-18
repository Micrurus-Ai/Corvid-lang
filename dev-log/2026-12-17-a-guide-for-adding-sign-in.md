# A guide for adding sign-in

2026-12-17. Market readiness item 180, with 164 (the `identity` block explained) and the guide's part of 160.

## What was done

`docs/guides/auth.md` is rewritten for someone adding sign-in to their application. It runs in this order:

- a whole example;
- the `identity` block, each line with its allowed values;
- who may call a route or an action, and what a caller is answered;
- knowing who called (`actor`, `Caller`, and `actor` as an `Option` under `requires anyone`);
- a browser with nobody signed in;
- trying it on one's own computer with `--dev-sign-in`;
- giving people roles, and an assistant acting for a person;
- approvals from the browser and the command line;
- running it for real, and what is not built yet.

Taken out: source paths, the names of pieces of work, links into working notes, and the table of internal guarantee entries, which said nothing a reader could act on.

## Found and corrected

Every command in the old guide was checked against `corvid --help`. Four statements were wrong:

- `corvid approvals approve <id> --actor-id <reviewer>`. The command takes `--tenant`, `--actor` and `--role`.
- `corvid approvals export --since <iso-timestamp>`. It takes `--since-ms`.
- "Replay an approval session" with `corvid replay approvals.jsonl`. `corvid replay` replays a recorded run of a program, not an approval export.
- "Development sign-ins are kept in memory, even when `CORVID_SERVE_DATA_DIR` is set." Since item 173 they are kept in a file of their own there, `dev-sign-in.sqlite`, opened only with the flag. The project board's README said the flag "stores no users"; it is corrected, and its link points at the renamed section.

## Tested

- Both Corvid examples in the guide pass `corvid check`. The whole example needs `requires anyone` with `actor` (#813), and the guide links the `stops at` assertion (#812), so this branch is built on both.
- The docs drift gate, the CLI reference check and the book's snippets passed.
- Every command shown is one `corvid --help` lists, with the flags it lists.
- Not tested: the guide read by a newcomer.
