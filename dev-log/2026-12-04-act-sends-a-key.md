# 2026-12-04: `corvid act --server` retries safely (RA-2, command-line half)

When the program's contract lists `retries` (a server declares `retries answered for:`), `corvid act --server` names its call with one random 128-bit key. It sends the same call again with that key after a dropped connection, or while the server answers `409 retry_in_progress`, up to three attempts. The server answers it once, so the action never runs twice.

Without `retries` the command sends no key and never sends a call twice. A blind resend could run the action again, and a key to a server that keeps no answers is refused.

Test: the end-to-end `corvid act --server` test now runs against a server that declares `retries answered for: 24 hours`. A key it did not honor would be refused with `400`. The long-running-action `act` test still covers a server without it. The TypeScript client's half is frontend development's.
