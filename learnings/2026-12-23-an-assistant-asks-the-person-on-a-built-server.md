# An assistant asks the person on a built server

A server built with `corvid build --target=server` now holds an assistant's call that waits for the person, as `corvid serve` does. Such a call comes from an action whose line says `assistants: confirm`, or a grant that names the action at `confirm`. The assistant is answered `confirmation_required`, with the paths to confirm and to decline. The person, and nobody else, decides with their own session at `POST /__confirmations/<id>/confirm` or `/decline`, within 15 minutes.

A confirmed call runs as that person, with their authority checked again at that moment. The person's history shows what the assistant asked, what they decided, and how the call ended, or why it did not run.

Under a `confirm` grant, `POST /actions/<name>` is refused `403 confirmation_required`, so the assistant asks through `/mcp`.
