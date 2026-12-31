# A server's own conflict has a name in the clients

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**`code` on the generated clients' errors.** `CorvidError` in TypeScript and `CorvidHTTPError` in Python have `code`, the server's own name for a refusal, such as `not_granted` or `call_stopped_part_way`. Write the Python client again to have it.

## Changed

**The message of a `CorvidError`** ends with the server's name and sentence when it gave them: "Corvid request failed with status 409: retry_in_progress: ...". It was the status alone. Read `status` and `code`, not the message, to decide what to do.
