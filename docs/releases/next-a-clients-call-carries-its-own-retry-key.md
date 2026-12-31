# A generated client's call carries its own retry key

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**A program can send a call again through its generated client and have the action run once,** when the server says `retries answered for:`: `api.buy(ticket, { retryKey })` in TypeScript, `client.buy(ticket, retry_key=key)` in Python. Only an action that takes a key has the argument.

Calls written before work as they did. To get the argument, write your client again and use the `@corvid-lang/client` that matches your `corvid`.
