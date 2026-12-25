# A confirmed call records its confirmation in its own run

When a program declares `traces:` and an assistant's call waits for the person (`assistants: confirm`, or a grant that names the action at `confirm`), `corvid serve` now records it the way a server built with `corvid build --target server` does:

- The held call is a run of its own. Its trace holds `route.request` for `POST /actions/<name>`, then the `assistant.confirmation` event with status `proposed`. `corvid serve`'s held answer names the run in the `Corvid-Run` header; a built server's held answer does not name it yet.
- When the person confirms it (`POST /__confirmations/<id>/confirm`), the confirmed call's run holds `route.request`, then `assistant.confirmation` with status `confirmed`, then the call's `action` event.

Before, `corvid serve` recorded both confirmation events outside every run, and the held call was no run at all, so a call's trace did not say it had been proposed to or confirmed by the person.

What either server answers is otherwise unchanged. The person's history (`/__activity`) is unchanged.
