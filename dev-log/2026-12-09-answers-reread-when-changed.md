### A changed answers file is read again (market readiness 17)

**Why.** `RecordedAnswers` read a prompt's `answers/<prompt>.jsonl` the first time the prompt was asked and kept it for the life of the process. Under `corvid serve`, an answer added after that first call was never seen: the page kept failing with "no recorded answer" until the server was restarted. Since item 16 the message gives a line to paste, so pasting it and seeing the same failure was the next thing a newcomer met.

**What changed.** Each prompt's answers are kept with the state of the file they came from: its write time and length, or "not there". Before answering, the file's state is taken again; when it differs, the file is read again. A file that fails to read keeps nothing, so the next call tries it again instead of serving what it used to hold.

**Design.** The roadmap item said "reload on change in dev mode". Reading again whenever the file changed, in every command, is simpler and stronger: there is no mode to turn on and no second behaviour to explain, and one `stat` per model call costs nothing next to the call. A file watcher was considered and not used: it adds a thread and a dependency for the same result. The state is taken before the read, so a write landing between the two leaves an older state and the next call reads again. One limit is stated in the code and the reference: an edit that keeps the file's length, made inside the file system's time step, is seen at the next change.

**Three tiers.** AI: a developer shaping an assistant's answers edits a file and reloads the page. Frontend and backend: a served page or route that calls a prompt picks up the new answer on its next request.

**Tested.** A runtime test adds the file after a refusal, adds a line, changes an answer, breaks the file and mends it, and removes it, checking the answer after each. It passes with the change and fails with the first read kept (run both ways). Not tested: `corvid serve` end to end; the server reaches this code through the same adapter.
