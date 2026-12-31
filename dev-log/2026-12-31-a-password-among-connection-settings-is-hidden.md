# A password among connection settings is hidden

The first half of readiness item 835. The runtime finds the password of each address it connects to, and of each its environment holds, so that it can replace it in text it writes. It looked only for addresses with `://`, and PostgreSQL also takes one written as settings.

**The rule.** The whole text must be settings, and one must say where or who (`host`, `hostaddr`, `user`, `dbname`). The value of every environment variable is read by this rule, so a sentence that happens to say `password=` must not turn a common word into a secret. A password that another setting also holds (`user=postgres password=postgres`) is left out, as it is in an address with slashes.

It is in the file `corvid build` writes into a generated server, so a built server's own process follows it too.

**Left open:** a credential in an address's path. Nothing in its shape says it is one.

**Tested.** On Linux: the rule's own cases, the runtime's 32 redaction tests and 10 on hidden secrets, and the two tests that search a server's log, which build a server with this file in it. **Not tested:** a real PostgreSQL failing with an address written so.
