# 2026-12-08: a failure in a match arm, guard or parallel work inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, a failure in a `match` arm's body, a `match` guard, a `parallel:` arm or a `parallel for` body now returns `CORVID_CALL_RUNTIME_ERROR` to the host instead of ending it. A failure inside a lambda still ends the host for now.
