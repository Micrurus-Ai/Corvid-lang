# An approval that was not needed says so

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

- **A request that ran without needing its approval reads `not_needed`, where it read `denied`.** Approving a request runs it again from its start. When it then ends without reaching its `approve` (the row it was about is gone, say), its work is done and nothing was approved. The reviewer was already answered `status: "not_needed"`. Everyone who read the approval afterwards read `status: "denied"` with `ran: "yes"`, of a request nobody denied. Now `GET /__approvals/<id>` answers `status: "not_needed"`, `ran: "yes"` and a `detail` ("This ran without needing approval, so nobody approved or denied it."), to the person who asked and to a reviewer. A second decision on it is answered `409 approval_already_decided` with `status: "not_needed"`. The record of the call (`GET /__activity`) says the review was `not_needed` and who pressed Approve, where it stayed `pending`. `corvid approvals explain` says "Not needed", where it said "Denied ... refused by". On `corvid serve` and a built server.
  - `ran` is unchanged, and so is the page a person sees: "Done ... has run. It turned out not to need approval."
  - A reviewer's no is still `denied` with `ran: "no"`. A decision a server stopped in the middle of is still `denied` with `ran: "unknown"`.
  - Approvals closed this way by an earlier release stay `denied` in the store, with `ran: "yes"`. They are not rewritten.
  - **What to do:** a program that waits on an approval and reads `denied` as "refused, nothing ran" was told wrongly in this case, and is now told `not_needed`; add it to the statuses that end the wait, and read `result`. `corvid approvals list --status denied` no longer lists these; use `--status not_needed`. Servers that share a data directory should run the same release: an older one does not know the word.
- **`409 approval_already_decided` says how the request ended, in words.** The answer gains `detail`, such as "This request was already approved." A reviewer's browser was shown the code `approval_already_decided`; it is now shown the sentence. `error`, `id` and `status` are unchanged. Both servers. **What to do:** nothing, unless a program compares the whole body key for key.

## What did not change

- The approvals table keeps its shape. A data directory written by an earlier release opens and reads as before.
