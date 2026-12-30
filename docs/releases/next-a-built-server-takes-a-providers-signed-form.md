# A built server takes a provider's signed form

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What was fixed

**A built server refused every delivery to a route that is both `form` and `verified`.** A chat service signs a slash command and posts it as a form; a correctly signed one was answered `401 webhook_signature_invalid`, and the handler never ran. The server had put one line of its own before the form, and the signature was checked over that line and the form together. It is now checked over the bytes the provider signed.

| Sent to `route POST "/slack" form Command verified slack(...)` on a built server | Before | Now |
| --- | --- | --- |
| a correctly signed form | `401` | `200`, and the handler runs |
| a form changed after it was signed, or unsigned | `401` | the same |
| a correctly signed body of another media type | `401` | `415`, as `corvid serve` answers |

**Who was affected:** a program that serves such a route from a server made by `corvid build --target=server`, with a nightly build from 2026-12-26 to 2026-12-29. No numbered release has the fault: 0.2.7-beta.2 and earlier refuse to build a server with a `verified` route. `corvid serve` took these deliveries throughout, and a `verified` route that takes a JSON or `Bytes` body was never affected.

No delivery was accepted that should not have been. **What to do:** build the server again. A provider that stopped sending after repeated failures may need the address turned on again.
