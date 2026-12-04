# 2026-12-03: a refused approval inside a library no longer crashes its host

When a program calls a compiled Corvid library through `corvid_call_agent`, an approval refused inside the agent now comes back as `CORVID_CALL_APPROVAL_REQUIRED`, with the approval's name and arguments. A spent budget comes back as `CORVID_CALL_BUDGET_EXCEEDED`, and a failing tool or prompt as `CORVID_CALL_RUNTIME_ERROR` with its message. Before, each of these ended the host program. Overflow inside a library still ends the host; that is the next step.
