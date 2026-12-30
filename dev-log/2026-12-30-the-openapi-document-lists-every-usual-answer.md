# The OpenAPI document lists every usual answer

Two AI testers found on 30 December that an action behind `@approval` listed `200` and `400` only, though its usual answer is `202`. A client made from that document misreads every call.

The contract already carries who may call an action and who approves it, so `emit_openapi` now writes `401`, `403` and `202` from it. The `202`'s body is the runtime's, and a test there holds the two together. The default `422` is left out when every case of the error type names its own status.

**Left as it is.** A route that answers a page does not list the `303` of a redirect page or a `return status 422` in its body. The contract does not carry either, and this is filed.
