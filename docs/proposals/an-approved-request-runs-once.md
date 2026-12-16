# An approved request runs once

**Status:** decided 2026-12-16. Built in three slices, listed at the end; the first two are built, and the third (a person sees it) is open. Market readiness item 148, issue [#666](https://github.com/Micrurus-Ai/Corvid-lang/issues/666).

## The problem

Approving runs the held request first and records the decision after, so that a request that fails stays pending and can be approved again. Between the two, the approval still reads `pending`.

One server keeps a note, in its own memory, of the approvals it is deciding, and tells a second decision that one is in progress. Two `corvid serve` processes sharing one `CORVID_SERVE_DATA_DIR` do not share that note. Two approvals of the same request arriving together, one at each, both read `pending` and both run the request. The queue then accepts one decision and refuses the other, which keeps the record right and does not undo the second run. A refund is paid twice.

A denial has the same gap: it can be recorded by one server while the other is running the request.

## The design

The note moves into the approval's own store, where every server reads it.

### A decision is begun, then recorded

The queue gains a table of decisions in progress: the approval, the server deciding it, and since when. An approval has at most one row.

1. **Begin.** In one transaction the queue reads the approval, refuses when it is not pending, refuses when a decision is in progress, and otherwise writes the row. Two servers that begin together are ordered by the store; one begins and the other is refused.
2. **Run.** Only the server that began runs the held request.
3. **Record.** Approving or denying changes the status and removes the row in one transaction, and only for the server that began.
4. **Give back.** When the request fails, or is refused before it runs, the server removes its row and the approval is pending again, as today.

The status column does not gain a value. An approval being decided still reads `pending` to everything that reads status today: the requester's poll address, the list, `corvid approvals`. A reviewer's view gains one field saying a decision is in progress and since when.

The decisions that do not go through "begin" are held to the same rule: `corvid approvals approve`, `deny` and `expire`, and a server's own expiry, are refused while a decision is in progress, with a message that says so.

### A server that stops while deciding

A server can stop between "begin" and "record": the machine loses power, the process is killed. Its row stays. Nobody can tell from the store whether the request ran, half ran, or never started.

That row is never removed silently. Removing it would put the approval back to pending, and the next approval would run a request that may already have run. This is the fault being fixed.

Instead the approval reads as **interrupted** to a reviewer:

- Approving is refused with `409 decision_interrupted`: "a server stopped while deciding this approval, so its request may have run. Check whether it did. Then deny this approval to close it, and send the request again if it did not run."
- Denying is accepted. It closes the approval as denied, and the audit record says it was closed after an interrupted decision, by whom, and which server had begun.

The person decides, with the fact in front of them. Corvid does not guess.

### How a server knows another is gone

Whoever decides is a **decider**: a value the caller makes and passes to the store. It takes a name at random and holds a lock on a file of that name under the data directory for as long as it lives. `corvid serve` makes one at start and keeps it. A built server, which runs one process per request, makes one in the process that decides, so a runner that is killed leaves a decision that reads as interrupted, which is true. A decider that ends cleanly removes its file.

Whether a decider is alive is a function of the data directory and the name, callable from any process. The operating system releases the lock when the process ends, however it ends. A decision in progress whose server's lock can be taken belongs to a server that is gone.

This is how held uploads already tell a live server's directory from a dead one's (`held_upload.rs`). The lock is lifted into one small module that both use, so there is one implementation.

A decision in progress whose server is alive is answered as today: `409 decision_in_progress`.

The two refusals, `decision_in_progress` and `decision_interrupted`, are written once in the runtime beside the reviewer's other refusals, for both servers.

A row carrying this server's own name that this server is not deciding (it failed to give the row back, for example the store refused the write) is treated as interrupted too. The server's in-memory note of what it is deciding stays, for this one purpose.

Without a data directory the queue is in memory and belongs to one process. Nothing is shared, and the same code runs with no file lock.

## What is not chosen, and why

- **A new status value, `deciding`.** Every reader that asks "is it pending" would have to learn it, in this release and in every program reading the store, and an older release would read a status it does not know. The stability page promises that data written by one release is read by the next; a separate table keeps the promise in both directions.
- **A claim that expires after a time.** A request that runs longer than the time is then run a second time by the next approval. Any time limit is a guess about how long someone's request takes. The lock on a file is a fact.
- **Record the decision first, then run.** This is how it worked before, and a request that failed was left approved and gone, with no way to try again. Running first is kept.
- **Release an interrupted decision automatically at start.** A single server that restarts could clear its own old rows. It cannot know whether the request ran, so the next approval could run it twice. Refused for the reason this change exists.
- **Refuse to start a second server on one data directory.** It would remove the fault and with it a deployment people use: two servers behind one address. Corvid should hold at full scale, so the store is made right instead.

## The three tiers

- **Backend.** The store knows a decision is in progress, who began it and when, and whether that server is alive. It answers the question once for every caller.
- **Interface.** The built-in approvals page shows "being decided since …" or "interrupted: the request may have run", and offers only what is allowed (deny, for an interrupted one), with no code from the developer.
- **AI.** An assistant that may decide approvals goes through the same endpoint and receives the same typed refusals, `decision_in_progress` and `decision_interrupted`. It cannot run a request twice by asking twice, and the interrupted case always reaches a person, since only a denial closes it.

## Stability

Read against [what may change, and how you will be told](../stability.md).

- The new table is created when missing. A store written by 0.2.4 or earlier is read unchanged, and the compatibility tests hold that.
- No status value changes. `decision_in_progress` keeps its meaning. `decision_interrupted` is new.
- An older server sharing a data directory with a newer one does not read the table, so the pair is not protected. The release notes say to run the same release on every process.

## What stays narrow

SQLite on a network file system does not keep its own locks reliably, and neither does the file lock. A data directory shared between machines is therefore not protected by this change. The second slice says so in the deployment guide, and the first adds the widening to the backend list: a store that several machines can share.

## Slices

1. **The store.** The table; begin, give back, record for the server that began, close an interrupted decision; the other decisions refused while one is in progress; an expiry that changed nothing no longer audits one. The shared lock module, with held uploads moved onto it. Tests: two connections to one file begin together and exactly one begins; a record by a server that did not begin is refused; a decision whose server is gone can only be denied. No endpoint changes, so nothing a user sees changes yet.
2. **The server uses it.** The approve and deny endpoints begin and record through the store. Test: two real `corvid serve` processes on one data directory, approved together, run the request once. This is the test that fails today, and it closes item 148. Waits for the reviewer check now being moved in the same file ([#664](https://github.com/Micrurus-Ai/Corvid-lang/pull/664)).
3. **A person sees it.** The reviewer's view and the approvals page show a decision in progress and an interrupted one, checked in a browser with a keyboard and a screen reader's names.

## Out of scope

A decision made by a built server (`corvid build --target=server`) uses the same store functions when approvals are built there. Nothing in this proposal is specific to `corvid serve`.
