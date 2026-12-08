# 2026-12-08: a direct call into a library returns its failure, and a refused approval stops it

A host that calls an exported agent's symbol directly, rather than through `corvid_call_agent`, no longer has its program ended by a failure inside. The call returns zero bits (a null pointer for a `String`), and the host reads the status and message with `int corvid_last_failure(CorvidCallStatus* status, char** message)`, declared in the generated header. Reading it clears it, and each call starts with none recorded.

Fixed: in v0.2.0, an approval the approver refused inside a direct call was only printed, and the agent went on to run what the approval guarded. The agent now stops, and `corvid_last_failure` reports `ApprovalRequired`. Calls through `corvid_call_agent` were not affected.
