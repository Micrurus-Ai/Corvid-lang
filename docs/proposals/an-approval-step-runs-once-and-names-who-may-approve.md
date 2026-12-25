# An approval step runs once, and names who may approve it

**Status:** Proposed 2026-12-23. Approved in writing by the owner on 2026-12-23, to be built before the launch. The owner's answers:

1. 247's change of meaning: approved, before the launch.
2. The required `reviewers:` and the random-token rule: a warning first, an error later (two releases and six months); `corvid fmt` adds `reviewers: may_repeat`.
3. The spellings `reviewers: different | may_repeat` and `approve X(...) by "role"`: yes, as written.
4. Under `reviewers: different`, a reviewer who approved an earlier step may deny a later one, because a denial runs nothing.
5. Durable jobs saving table writes, HTTP calls and clock reads: yes, in a separate proposal after slice 1.
6. (2026-12-24) The table-read refinement found while building 247: which reads are served and which run fresh (see "What is recorded"). "Yes, keep the refinement."

Built so far: 247 on `corvid serve` and in the shared runtime (#1250, #1259); 248 on `corvid serve` (`reviewers:`, `by "role"`, warning W0102 and `corvid fmt`) (#1261), and on a built server (2026-12-24: the route table's `@approval` answers `step_policy`, `approve` passes its `by` role, and a held run's grant line carries the next step's role). The built server's half of 247 is Mac's (#1253).

Market readiness items 247 and 248, both found 2026-12-21 while building [several approvals in one request](several-approvals-in-one-request.md) (item 71). That proposal filed both as its slices 2 and 3; this is their design.

## The two problems

**247. Each approval runs the request again from its start.** A request held at an `approve` is kept as its typed arguments ([durable held requests](durable-held-requests.md)). When a reviewer approves, the server runs the request again from the first line, under an approver that says yes to the steps already approved (`granted_approval::GrantedApprover`). Everything before the `approve` runs again: on the request, and once more on each step's approval. A request with two steps runs what comes before its first `approve` three times. A write, an email, a payment call or a model call (and its cost) there happens more than once, and nothing says so. The book now tells people to read and check before an `approve` and change things after the last one. That is advice, not a guarantee.

There is a second, quieter fault. A model's answer is not the same twice. A request that asks a model to draft the reason a reviewer sees, and passes that draft to `approve`, gets a new draft on the approval's run, which no longer matches what the reviewer approved, and is refused `409 approval_changed`. A request whose approval depends on a model cannot complete today.

**248. One reviewer may approve every step.** The queue keeps the person who asked from deciding any step of their own request. It does not keep one reviewer from approving step one and then step two. A change approval followed by a release approval, or a manager's sign-off followed by finance's, is often meant to be two people. Today "two steps were approved" does not mean "two people approved".

## What happens today, for each way of running

| Where | 247 | 248 |
|---|---|---|
| `corvid serve` | Runs from the start on each approval, through the interpreter. | Any reviewer holding the role may approve each step. |
| A built server (`corvid build --target=server`) | The same: its runner starts a child run of the compiled handler on each approval (`held_run_exports.rs`), under the same `GrantedApprover`. | The same queue code, the same rule. |
| `corvid run` | One run; each `approve` asked at the terminal in turn. Nothing runs twice. | One person answers at the terminal. |
| `corvid test` | One run; `approvals: approve all` answers each. Nothing runs twice. | Not applicable. |

Only the two servers re-run, and only the two servers have more than one person. Both decide through `corvid_runtime::approval_decisions::approve`, so each fix below is written once.

## The design, in a realistic program

A supplier payment over $10,000 needs a manager's sign-off and then finance's, and they must be two people. A model writes the one-line summary both reviewers read.

```corvid
database books:
    engine: sqlite
    location: "books.sqlite"

table Payment in books:
    key id: Int
    supplier: String
    amount_cents: Int
    reason: String
    status: String

type PayRequest:
    id: Int
    supplier: String
    amount_cents: Int
    reason: String

effect llm_call:
    cost: $0.01

prompt summarize_for_reviewer(supplier: String, amount_cents: Int, reason: String) -> String uses llm_call:
    "In one sentence, say what this payment is for and anything unusual about it: {supplier}, {amount_cents} cents, because {reason}"

agent pay_supplier(ask: PayRequest) -> String:
    summary = summarize_for_reviewer(ask.supplier, ask.amount_cents, ask.reason)
    recorded = match Payment.insert(Payment(ask.id, ask.supplier, ask.amount_cents, ask.reason, "waiting")):
        Ok(saved) -> true
        Err(_) -> false
    if not recorded:
        return "payment " + ask.id.to_string() + " was already asked for"
    if ask.amount_cents > 1000000:
        approve ManagerSignOff(ask.id, ask.supplier, ask.amount_cents, summary) by "manager"
        approve FinanceSignOff(ask.id, ask.supplier, ask.amount_cents, summary) by "finance"
    return match Payment.get(ask.id):
        None -> "no such payment"
        Some(payment) -> match Payment.save(Payment { status: "paid", ..payment }):
            Ok(saved) -> "paid " + saved.id.to_string()
            Err(_) -> "could not record the payment"

identity staff:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("accounts")
    roles:
        clerk: "payments.ask"
        manager: "approvals.decide"
        finance: "approvals.decide"

traces: none

server accounts:
    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 86400000, max_cost_usd: $0.05, irreversible: true, reviewers: different)
    route POST "/pay" body PayRequest -> json String requires authenticated:
        return pay_supplier(body)
```

What this program does today, with a $25,000 payment:

1. The request runs `summarize_for_reviewer` (one model call, charged), inserts the `waiting` row and stops at `ManagerSignOff`.
2. The manager approves. The request runs from the start: a second model call, charged, with a different summary, so `ManagerSignOff` is reached with other arguments than were approved. The reviewer is answered `409 approval_changed`. If the model happened to give the same words, the insert finds the row already there, `recorded` is false, and the request answers "payment 7 was already asked for" and never pays.
3. If it did get past both, the same manager could approve `FinanceSignOff` too.

What it does with this proposal:

1. The request runs the model call and the insert, and each result is **recorded** with the held request. It stops at `ManagerSignOff`.
2. The manager approves. The run starts again, but the model call and the insert are **served** from the record: no second call, no second charge, no second row. The summary is the one the manager read. It reaches `FinanceSignOff` and stops there.
3. A finance reviewer opens the list. If the person signed in is the manager who approved step one (someone can hold both roles), **Approve** is not offered: "You approved an earlier step of this request. It needs a different person." Another finance reviewer approves, the run is served up to `FinanceSignOff`, and then the `Payment.save` runs, once.

## 247: a held request records what it did, and is served it on each approval

### The choice

| | Runs on both engines | What native code needs | Verdict |
|---|---|---|---|
| **(a) Record each call's result before the approval and serve it on the next run** | Yes. The record and the lookup are in `corvid-runtime`, which both engines call for every model call, tool call and table operation. | No change to compiled code. The runner's child run is bound to the record, as a native durable job is bound to its journal. | **Chosen.** |
| (b) Suspend the run at the `approve` and continue it later | The interpreter could keep its frames. Native code cannot. | Every entry point that can be held compiled as a state machine whose live values can be written to disk: open database handles, streams, uploads, closures. A built server runs one process per request, so the stack is gone when the process ends; it must be serialized, and read back by a process of a later build. | Refused. Months of codegen work for one feature, and a continuation of old code cannot run on new code: every deploy would void every waiting approval. |
| (c) Refuse at compile time anything before an `approve` that writes, calls out or costs | Yes. | A checker rule only. | Refused as the design. It forbids the case Corvid most needs, a model drafting what a person approves, and leaves the second fault (a new model answer on each run) in place. One part of it is kept: see random tokens below. |

Option (a) is how Corvid already resumes work. A durable job records every model and tool call's result in its journal and, when it runs again from the start, serves each one instead of calling again (`runtime/job_journal.rs`, batch requests BR-1). Native durable jobs read and write the same journal (ND-1), so a job started on one engine resumes on the other and repeats nothing. A held request is the same shape: a run that stops, and later runs again from its start. It reuses that journal, under the single-source rule, instead of building a second one.

### What is recorded, and what runs again

On every run of a held request, each call is looked up by the journal's existing label: its kind, a fingerprint of what it is, and how many identical calls came before it in this run (`call/<kind>/<fingerprint>/<occurrence>`), so a reordering of other calls does not move it.

**Recorded and served:**

- model calls (the answer and its token usage), a function-calling prompt's turns and functions included;
- tool calls. These include the standard library's tools: reading the clock, making a random value, `uuid`, reading and writing files, and HTTP through `std` tools. They also include connector operations, which `call_tool` dispatches after the journal lookup. All of them cross as tool calls on both engines, so they are covered with no code of their own. A built-in the interpreter alone runs has no native side, and so nothing to add there;
- table writes (`insert`, `add`, `save`, `delete`), by the names they are already traced under, `table:<Table>.<op>`;
- table reads (`get`, queries, aggregates) of a table the request writes. Run again, such a read would see the request's own earlier write: `count()` would read 1 where it read 0, and the request would take another path than the one the reviewer was shown.

**Run again, live, on every run:**

- reads of a table the request never writes. These are the request's checks. Reading them fresh is what lets a run notice that data changed since the reviewer looked. If a fresh read makes the run reach an `approve` with other values, today's `409 approval_changed` still says so; if it no longer reaches it, the approval is closed as not needed, as today. "Writes" means the record holds a write to that table from an earlier run;
- reading a secret. The journal never records a secret, as today.

(Corrected 2026-12-23 while building slice 2. This section first said every table read runs live. A test showed that breaks a request that reads a table and then writes it before an `approve`. Serving every read instead broke the data-changed refusals above. The rule now follows which tables the request writes. The owner approved this refinement in writing on 2026-12-24: "Yes, keep the refinement".)

**Only successful results are recorded.** A call that failed is called again on the next run, as a durable job retries.

### Three modes in one run

The record is a list; a run walks it in one of three modes. `GrantedApprover` already knows which applies, because it counts the steps it has answered.

1. **Until the run passes the last approved step, every recorded call must be served.** A call there that is not in the record (the program changed, or a fresh read changed what it would write) is not made. The run stops and the reviewer is answered `409 work_before_approval_changed`: "Before `FinanceSignOff`, this request now calls `Payment.insert` with other values than when it was asked, so it would do it a second time. Nothing ran. Deny it, and ask again." The approval stays pending, as for `approval_changed`.
2. **After the last approved step, calls run live and are recorded.** This is the work the reviewer approved. It is recorded so that a run that fails partway and is approved again (a request that fails stays pending, as today) repeats none of the calls that finished.
3. **On the first run, before any approval,** everything runs live and is recorded, up to the first `approve`.

So, across all of a request's runs, each recorded call is made at most once, and work between two steps is done once, on the run that passes the first of them, as its reviewer approved.

### Effects, budgets, traces and replay

- **Effects.** No effect row changes. The compiler's rule that a dangerous call comes after its `approve` is unchanged. What changes is that a write or a call before an `approve` is now safe to write: it happens once.
- **Budgets and cost.** A served model call is not charged again: the journal already records it to the trace with `cost_usd: 0` and its original cost as `journal_cost_usd`, and leaves the usage ledger alone. For `@budget` and `max_cost_usd`, a served call counts at its recorded cost, as if it had just been made. So every run of the request sees the cost of the whole request, exactly as one uninterrupted run would, and the money is spent once. Slice 1 holds this with a test on both a held request and a durable job, so the two keep one rule.
- **Traces.** Each run is a run of its own in the trace, as today. A served model call's usage event has `journaled: true`. Every served call, of any kind, is followed by the host event `approval.served_from_record` naming it (`held_record::SERVED_EVENT`). So a trace says which calls were made and which were served. The final run's trace has each step's decision, answered from the queue's record.
- **Replay.** `corvid replay` of any run serves calls from that run's trace, never from the journal; the journal is off while replaying, as it is for durable jobs today. A replay gives the same answer the run gave.
- **A server restart.** The record is stored with the held request, in a new table beside `held_requests` in the data directory, written as each call finishes. A held request that survives a restart survives with its record. Without `CORVID_SERVE_DATA_DIR` both are in memory, as held requests are today. The record is deleted with the held request: on the last step's decision, a denial, or expiry (durable held requests HR-3), so it is kept no longer than the approval's declared `expires_ms`. A first run that stops before it is held (the machine loses power) leaves a record that no held request names; the server removes such records at start once they are an hour old, as a built server already sweeps kept uploads.
- **A server that stops while deciding** still makes the approval read as interrupted, and approving it is still refused. The record does tell us which calls after the approval finished, but not whether one in flight reached the outside world, so a person still decides. Showing the reviewer the finished calls is filed, not built here.
- **The program edited while a request waits.** A changed agent or parameter type is refused, as today (`held_request_changed`). A changed body that makes a different call before an approved step is refused by mode 1 above. Old work never runs against new code, and nothing is done twice.

### Random tokens before an `approve`

A random token (a session token, a password-reset code) is never recorded anywhere, because it may be a secret. Made before an `approve`, it would be made again, different, on each run; if it reaches a recorded call, mode 1 refuses the run every time. The checker therefore refuses a random token made before an `approve` in an entry point that can be held, naming the line: "this token would be made again when the request is approved; make it after the last `approve`". This removes a failure mode, so it is the design, not a narrowing. Because it can stop a program compiling that compiles today, it is a warning first (see Stability).

### What native code needs

- **Nothing in compiled code.** Every recorded kind of call already crosses into `corvid-runtime` from native code. Model and tool calls (the standard library's clock, random and HTTP tools among them) go through the dispatch exports. Table operations go through `table_exports.rs`, under the same `table:<Table>.<op>` names, into `Runtime::table_*`. The lookup lives in those runtime functions (`job_journal::journal_lookup`, `table_replay::recorded_table_op`), which the interpreter calls too. ffi_bridge has no exports of its own for the clock, randomness or HTTP; only instant arithmetic, which records nothing.
- **The runner's child is bound to the record.** `HeldRun`, the line the runner gives its child run, gains the held request's record key. The child opens `HeldRequestStore` in the data directory and binds `HeldRecord::approved_run(store, key, granted)` with `Runtime::with_held_record`, as a native durable job binds itself with `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`. A run started with `check: true` ends before the handler runs: it neither opens nor creates a record. The `GrantSeen` line back to the runner gains the call the record refused (`GrantedApprover::work_changed`), so the runner answers `409 work_before_approval_changed`, as `approval_decisions::approve` already does when it sees it.
- **The first run records too.** A built server's handler process binds `HeldRecord::first_run` under `held_record::fresh_key()`. When it holds the request, it links the key (`HeldRequestStore::hold_with_record`). A request that does not wait for approval, or that joins an approval already waiting, drops its key (`HeldRequestStore::drop_record`), never links it. The server sweeps orphaned records at start (`sweep_records`).
- **Each call is committed when it finishes**, in a write of its own (`CallRecordStore::record`). A child process killed mid-run leaves every call that finished, and the next approval repeats only the one that did not.
- **An upload in a call's arguments** is fingerprinted by its recording form (name, media type, size, SHA-256), never its bytes (`held_record::fingerprint_form`). A built server's held run gets an upload whose content stands for the kept file. Its arguments already cross in recording form, the digest coming from the kept file (`typed_json.rs`). An upload that arrives with its content is put in the same form, so the first run and the approval's run fingerprint alike.
- **The random-token refusal** is a checker rule, so both engines get it from one place.

### A request asked again joins before it runs

(Added 2026-12-24, readiness item 349, found with #1250.) The same request asked again while its approval waits joins that approval (readiness item 186). It used to find that out only at the `approve`: it ran its handler from the start, did the work before the `approve` (a write, a model call, a charge), and then joined, dropping its record. The record was dropped, but the work had already been done a second time.

**Is the identity at the start the identity at the approval? Yes, exactly.** A request's identity is the route or action, the person and the input as sent (`corvid_runtime::queue_approver::request_identity`). It does not include the approval's label or the `approve` statement's arguments. The queue joins on that text and the tenant alone, and when one step is approved the text moves to the next step (`approval_queue/steps.rs`), so the identity names the request at any step. Every part of it is known before the handler runs: both servers already computed it before the run, to give the approver. So the server can ask the queue before running, with the same text, and no case needs a label it cannot know yet.

**What the server does.** Before it runs the handler of an entry point behind `@approval`, for a signed-in caller, the server asks the queue whether the same request waits, in the caller's tenant and not expired (`ApprovalQueueRuntime::join_waiting`, through `QueueApprover::join_waiting`). If one does, it is marked asked again, exactly as a join at the `approve` marks it, and the request is answered `202` with that approval, as if its run had stopped there. The handler does not run: nothing is read, written, called or charged, and no record is made. If none waits, the request runs as before, and the join at the `approve` stays for the case below.

**Why answering without running is safe.** Joining decides nothing: the waiting approval still runs from its own record when it is approved, with its fresh reads. The second request's answer is the one its run would have given had it reached the `approve`. A run that would no longer reach it (its own first write is already there, say) would have given a different answer; but that answer came from a second write the person never meant, which is the fault being fixed.

**What remains.** Two of the same request sent at the same moment, before either is held, both pass the check, both run, and the second joins at the `approve` as before, so its work before the `approve` is done twice. Closing that needs the request to be reserved before it runs, not only when it is held; filed as its own item. A built server does the same since 2026-12-24. Once its handler's arguments are held, and before the handler runs, compiled code calls `corvid_route_join_waiting`. That export builds the same `QueueApprover` the `approve` uses (`approval_wait_exports::queue_approver`), with the same identity, and calls `join_waiting`. A joined request is answered `202` with the waiting approval, and nothing runs, is held or is kept.

### The same request sent at the same moment runs once

(Added 2026-12-25, readiness item 371, found with #1267.) The join before a run finds a request that already waits. Two of the same request that start before either waits both pass it, so both did their work before the `approve`. The request is now **reserved when its run starts**, in the approval queue's own store, by the same identity and tenant the join uses.

**What the server does.** Instead of only asking whether the request waits, the server starts the request's run (`corvid_runtime::request_run::start`). In one transaction on the queue's store, taken for writing at once so two processes cannot interleave it (`approval_queue/running.rs`): join the approval the same request waits for, if any; otherwise reserve the request for this run with a row naming the run and the process running it (its runner, the same `ApprovalDecider` that names a process deciding an approval); unless another run of it holds the row and its runner is alive, in which case the answer is "wait". A request told to wait asks again every 20 ms. When the first run ends, its row goes; the second then finds the approval the first reached and joins it, and is answered `202` with it. If the first ended without reaching an `approve` (a value, an error, a refusal), the second then runs, as any request sent after it would.

**Every exit releases the row.** The reservation is a value (`StartedRun`) the server holds until the request is answered; dropping it removes the row. A run that returns, fails, is refused or is queued drops it; so does a request whose caller hung up, since its future is dropped. A process that stops without dropping it (killed, a power cut) leaves its row naming a runner whose lock file is free, and the next run of the same request takes the row over, so nothing stays blocked across a restart. A row lasts at most as long as the run, or the process, that holds it, and there is at most one per request running.

**Why wait, not refuse.** The second request is the same request; the person asked once, twice. Waiting gives it the answer the first gets, with nothing done twice. Refusing it (`409`) would turn a double click into an error the page has to explain.

**Why the store, not memory.** A built server runs each request in its own process, and two `corvid serve` processes may share one data directory. The queue's store is what every one of them shares, and the join already lives there, so the join and the reservation are one transaction.

**Narrowed.** Only requests that can wait for approval are reserved: a signed-in caller of an entry point behind `@approval`, the requests that have an identity. On a built server the reservation is not taken yet; its half is open.

## 248: the program says whether one person may approve every step

### The policy

`@approval` gains one value, `reviewers:`, with two allowed answers:

| Value | Meaning |
|---|---|
| `reviewers: different` | No person approves two steps of one request. Each step is approved by someone who approved no earlier step. |
| `reviewers: may_repeat` | One reviewer may approve every step. Today's behaviour, now chosen out loud. |

Who may approve two steps is an access decision with more than one reasonable answer, so under "No hidden defaults" it is declared, never assumed. **An entry point behind `@approval` that can reach more than one `approve` must declare it.** Leaving it out is an error that names the decision and the two values:

```text
error: reviewer rule required
  --> main.cor:48
   |  `/pay` can ask for more than one approval: ManagerSignOff (line 30) and FinanceSignOff (line 31).
   |  Say whether one person may approve every step.
   | Help: add `reviewers: different` (each step by a different person) or
   |       `reviewers: may_repeat` (one person may approve them all) to its @approval
```

The compiler counts the `approve` statements an entry point can reach through calls, branches and loops. An `approve` in a loop, or one reachable through recursion, counts as more than one. An entry point that can reach at most one `approve` needs no `reviewers:`; written there, it is accepted and changes nothing.

The rule is checked in `corvid_runtime::approval_decisions::approve`, which both servers decide through, before the request runs: an earlier step of the same request whose recorded approver (`approver_actor_id`) is this reviewer refuses the approval. The rule is read from the program as it is now, through `DecisionServer::step_policy`, as `may_still_ask` reads the requester's rule; it is not stored with the approval. Steps of one request are decided one after another, so no second check at record time is needed: no earlier step can change while a later one is decided. (As built, 2026-12-24.)

- A reviewer who approved an earlier step and tries to approve a later one is answered `403 reviewer_decided_earlier_step`: "You approved an earlier step of this request (ManagerSignOff). It needs a different person."
- **Denying is open to any eligible reviewer**, including one who approved an earlier step. Denial ends the request and runs nothing, so it is the safe direction.
- A person is the signed-in identity the queue already records, in its tenant. An assistant deciding through a grant decides as the person who granted it, so it can never be the second person for the person it acts for.
- If every holder of the role has already approved an earlier step, the step waits until it expires, as any unattended approval does.

**A count of different people** needs no new syntax. A step reached twice is two steps ([several approvals](several-approvals-in-one-request.md)), so two signatures on a release are:

```corvid
    approve Release(version) by "release_manager"
    approve Release(version) by "release_manager"
```

with `reviewers: different`. A third line makes it three.

### A role for one step

Today every step takes the entry point's `role:`. Manager then finance needs a role per step. An `approve` may name its own role with `by`:

```corvid
approve FinanceSignOff(ask.id, ask.supplier, ask.amount_cents, summary) by "finance"
```

The role is checked as `role:` is today: declared in the program's `identity` block and granting `approvals.decide`, or it is an error naming it. A step without `by` takes `@approval`'s `role:`, which stays required. Every other value (risk, data, expiry, cost limit, whether it can be undone, `reviewers:`) is the entry point's, for every step. At the terminal (`corvid run`) the prompt shows the role, as it shows the risk.

**Simpler forms considered.** `reviewers: 2` (a number) reads as "two reviewers per step", which is not what it means. `separation: strict` is jargon. `each step: a different reviewer` (from item 71's note) is three words and a colon where one word does. A role list on `@approval` (`role: ["manager", "finance"]`) ties roles to steps by position, which a branch or loop breaks. `by "finance"` reads where the step is written, and says what a first-time reader would guess.

## The three tiers

- **Backend.** One record per held request, in the same journal durable jobs use, makes each call happen once on either engine. One check in the queue enforces the reviewer rule for both servers. The compiler knows how many steps each entry point can reach and asks for the rule only where it matters.
- **Interface.** The approvals page needs no code from the author. For each step it shows the step's role and, under `reviewers: different`, "needs someone who approved no earlier step", with the earlier steps and who approved them. To the reviewer who approved an earlier step it offers only **Deny**, with the reason in words. The model's summary a reviewer reads is the one that will be used, because it is served, not drawn again. The person who asked sees "Manager sign-off was approved by Mo. Finance sign-off is waiting for someone in finance." Checked with a keyboard and a screen reader's names before it ships.
- **AI.** An assistant that asks for an action behind `@approval` gets the same `202` and polls the same address. Each step in `steps` carries its `role` and the `reviewers` rule as typed fields, so it can tell its user exactly who must act next. A draft an assistant's model wrote before an approval is recorded once and reaches the reviewer and the final write unchanged, so "approve the AI's draft" now works on both servers. An assistant deciding approvals is held to `reviewers: different` as the person it acts for.

## Alternatives considered (beyond the three above)

- **Snapshot every read before the approval.** The run would be exactly what the reviewer saw. But a change since the reviewer looked would no longer be seen: `409 approval_changed` and "not needed" would be lost, and a write based on a stale read would be stopped only by `save`'s revision check, after the approval was spent. It is used only for tables the request itself writes, where a fresh read would be wrong.
- **Read every table fresh.** A request that reads a table and then writes it before an `approve` would read its own write on the approval's run and take another path. Refused for that reason, as above.
- **Make `reviewers: different` the default.** Safer, but a default for an access decision is what "No hidden defaults" forbids, and it would change what programs written for 0.2.7-beta.2 do.
- **Enforce `reviewers:` only on the approvals page.** A second server, `corvid approvals approve` or an assistant would get past it. The queue is the one place every decision goes through.

## Slices

Each feature is done only when one test runs the same program on `corvid serve` and on a built server and compares every answer. The serve half is the desktop session's; the built-server half is Mac's, started right after the serve half lands, per AGENTS.md.

1. **One journal for a job and a held request** (runtime, desktop). Lift the journal behind a store both a durable job's checkpoints and a held request's record can back. Add table writes, HTTP calls and clock and random reads to what a held run records. The new record table, its deletion with the held request and the start sweep. The three modes, driven by `GrantedApprover`. Tests: the store, the modes, and a served call counted by `@budget` at its recorded cost and not charged to the ledger, for a held request and a durable job.
2. **`corvid serve` runs a held request from its record** (desktop). First run records, each approval's run is served. `409 work_before_approval_changed`. Test, which fails today: the payment program above with two steps counts one model call, one insert and one save, across a restart between the steps; a changed body is refused with nothing run. Runs on the interpreter; native is open.
3. **A built server runs a held request from its record** (Mac). `HeldRun` carries the key; the handler's first run records. The test from slice 2 runs on both and compares. Closes 247.
4. **The random-token warning** (checker, desktop), shared by both engines; it becomes an error on the schedule in Stability.
5. **`reviewers:`** (grammar shared with the interface side: posted, and built after one working day without objection). Parser, checker and the "reviewer rule required" warning; the contract's approval entry gains `reviewers`; `corvid fmt` adds `reviewers: may_repeat` where it is missing; the queue's check at begin and record; `403 reviewer_decided_earlier_step`. Serve half desktop, built-server half Mac (the compiled route table carries the value to the queue, as it carries `role:` today). One test on both: the same reviewer refused on step two, a second reviewer accepted, the same reviewer allowed to deny. Closes 248.
6. **`approve ... by "role"`** (grammar shared; same wait). Checker; the role carried on the approval request; on a built server, the role crosses the `approve` export, one more argument written by codegen (Mac). One test on both: a manager cannot approve the finance step.
7. **What a person sees** (desktop). The approvals page, the requester's page and the book's chapter, checked in a browser with a keyboard and a screen reader's names.
8. **The warnings become errors** after the period in Stability, on the date the owner sets.

## Stability

Read against [what may change, and how you will be told](../stability.md).

- **247 changes what a correct program does,** under "Meaning". A program that writes, sends or calls a model before an `approve` now does it once where it did it on every run, and a run whose work before an approved step would differ is refused where it went ahead. A program that follows the book (reads before approvals, changes after) does the same work it does today, plus one: a model call before an approval is made once, and its answer no longer differs on approval. This needs the owner's written approval. Before building, slice 2 runs every example, recipe and reference application that uses `approve` on a server and lists here what changes.
- **The random-token rule** stops something compiling, so it is a warning for at least two releases and six months before it is an error.
- **248's required declaration** stops a program with several `approve` steps and no `reviewers:` compiling. Several approvals in one request shipped in 0.2.7-beta.2, so such programs exist. It is a warning first, for the same period, and `corvid fmt` adds `reviewers: may_repeat`, which keeps today's behaviour exactly. `reviewers: different` and `by "role"` are new and change nothing until written.
- **Stored data.** The approval store gains a table for held requests' records; a store written by an earlier release reads as before, with no records, and a request held by an earlier release is approved the old way (run from its start), which the release notes say. An older server sharing a data directory with a newer one does not read the table, so the release notes repeat: run the same release on every process.
- **Error codes.** `work_before_approval_changed` and `reviewer_decided_earlier_step` are new. `approval_changed` and `held_request_changed` keep their meanings.

**Release notes, drafted.**

- *What changed meaning:* "**A request held for approval does what comes before its `approve` once.** Before, each approval ran the request again from its start, so a write, a message or a model call before an `approve` happened again on each approval, and a model's new answer could make the approval fail with `409 approval_changed`. Now each call's result is recorded when the request is held and used again on approval; reads of your own tables still run fresh. If the request would now do something different before an approved step, it is refused with `409 work_before_approval_changed` and nothing runs. Both servers."
- *What breaks next:* "**An entry point that can ask for more than one approval must say whether one person may approve every step.** Add `reviewers: different` or `reviewers: may_repeat` to its `@approval`. `corvid fmt` adds `reviewers: may_repeat`, which keeps what it does today."
- *What breaks next:* "**A random token made before an `approve` in a request that can wait for approval.** Make it after the last `approve`."
- *New:* "**`reviewers: different` makes each step of a request a different person's decision**, enforced on every server." and "**`approve ... by "finance"` names the role that decides one step.**"

## Out of scope

- A step with a policy of its own beyond its role (another expiry, cost limit or risk).
- Several people deciding one step at once (a quorum on one approval). Two lines with `reviewers: different` cover the common case.
- Showing a reviewer which calls finished after an interrupted decision. The record makes it possible; filed, not built here.
- Recording table writes, HTTP calls and clock reads in a durable job's journal as well. It is the same weakness (a `Ticket.save` before a batch wait runs again on resume), and slice 1's shared store makes it one line, but it changes what a correct durable job does, so it is filed for its own decision.
- A data directory shared between machines over a network file system, which [an approved request runs once](an-approved-request-runs-once.md) already leaves out.

## Questions for the owner

Answered 2026-12-23; the answers are in the status line at the top.

1. Do you approve 247's change of meaning (work before an `approve` happens once; a run whose work before an approved step would differ is refused)? Recommended: yes.
2. Should the required `reviewers:` and the random-token rule be warnings for two releases and six months, or errors at once because several approvals has only been in a beta? Recommended: warnings first, as the stability page says.
3. Spellings: `reviewers: different | may_repeat`, and `approve ... by "role"`. Recommended: yes, as written.
4. Under `reviewers: different`, may a reviewer who approved an earlier step deny a later one? Recommended: yes; a denial runs nothing.
5. Should durable jobs record table writes, HTTP and clock reads too? Recommended: yes, proposed separately after slice 1.
