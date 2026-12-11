### The command line shows what an approval asks for

**Why.** Market readiness item 69. The server's answers gained an approval's arguments (#464). `corvid approvals queue`, `inspect`, `export`, `approve`, `deny`, `expire`, `delegate` and `batch` still printed the name alone, so an operator deciding from a terminal saw `CloseAsRefunded` and no ticket.

**What changed.** One function builds the summary every one of those commands prints. It now reads the approval's arguments from the queue, and the printed JSON carries `arguments`. Arguments that cannot be read are the command's error; an approval is never printed with them silently left out.

**Decision.** The summary function takes the queue, so no command can build a summary without the arguments. Adding them in the two read commands only would have left the others printing less than the server shows.

**Proof.** `an_approvals_arguments_are_shown_wherever_it_is`: the queue, one approval, the export, and the JSON printed for it; an approval asked with none shows none. The other approvals command tests pass.

**Not tested here.** The test was not run against the old code; it reads a field that did not exist. The commands were not run by hand against a store a server wrote.
