# An assistant runs an action on a built server

On a server built with `corvid build --target=server`, an assistant's `tools/call` now runs at once when the action's `assistants:` line says `allow`, and any grant it acts under names the action at `allow`. It is answered as under `corvid serve`:
- the action's result, as `{"status": "done", "result": ...}`;
- a refused input, as a tool error that names the field;
- an `approve` inside the action, as `approval_required`;
- a person who may not call it, refused.

The person's history records each call as their assistant's, with the grant's label when there is one.

A call that waits for the person's confirmation (`assistants: confirm`, or a grant at `confirm`) is not held on a built server yet. It is answered `501` with `confirmations_not_built`. Until then, hold it under `corvid serve`.
