# 2026-12-03: Call a signed-in action from the command line with a grant

**What shipped (assistant authority B11-5a).** `corvid act --server https://app.example --token-file grant.txt move_card --card 3 --to Done` calls an action that requires a signed-in caller as the person who made the grant.
- The input is checked locally by the same decoders every caller uses, then encoded by `encode_json_input`, the encoder durable runs already use, and posted to `POST /actions/<name>` with the grant as a bearer token.
- The server authorizes the call as any grant's call: the grant names the action at `allow`, the source offers it, and the person may call it at that moment.
- A success prints its JSON. Any other answer prints its status and error (`403 confirmation_required` for an action the grant offers with confirmation only) and exits 1.

**Safety choices.**
- **No token over plain HTTP to another machine.** `--server` must be `https://`, or `http://` to this machine.
- **No token file other users can read.** On Unix a token file with any group or other permission is refused, saying to `chmod 600` it, the way SSH treats a key. On Windows the file's access list is not checked yet; it is filed on the roadmap with the private-directory code that already exists for held uploads.
- **No redirects.** A redirect is never followed, so the token never reaches another host.

**One obvious way.** Without `--server`, a signed-in action is still refused, and the refusal now names the command to run instead of a roadmap id. Signing in from the command line with a device code was considered: a grant already exists, is bounded by the person's authority and a declared cap, and can be revoked. A second way to act as someone would add a credential to protect without letting the person do anything new.

**Three tiers:** the same action serves the page, assistants, workers and now an operator's terminal, under the one authority model.

**Tests:**
- `an_operator_calls_a_signed_in_action_with_a_grant_they_made`, against a real `corvid serve`: an allowed call prints its result, a confirm-only action is refused with `403 confirmation_required`, bad input is refused locally, a local call names the `--server` form, and plain HTTP to another machine is refused.
- Unit tests for the address and token-file rules.

**Next:** B11-5b, workers carrying the enqueuing person's grant.
