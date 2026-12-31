# A keyed call that stopped part way tells its retry so

Status: approved by the owner in writing on 2026-12-31, relayed by the session that builds `corvid serve`. The question was "May Mac build #1711? It stops a retry from silently repeating work such as a payment. I recommend yes." and the answer was "yes to all four". What the yes covers: a retry of a call that stopped part way is answered that the first call may have done part of its work, at once when the connection dropped and after about three minutes when the server crashed (ten minutes before this change); the work runs again only under a new key; an app that retries should handle the new answer; and the change has its own heading in the release notes. Letting a keyed call finish after its caller leaves is a later step and is not part of the yes. A change to what a caller sees beyond this goes back to the owner. Readiness 796.

## The problem

A caller sends `POST /actions/pay` with `Idempotency-Key: 7f3c…` and loses its connection: a phone goes into a tunnel. On both servers a plain call belongs to its caller's connection, so the call is stopped and no answer is kept. The app retries with the same key, as the key exists for, and:

- for ten minutes it is told `409 retry_in_progress`, "the first call with this key is still running", though nothing runs;
- after that the key is free, the retry is a first call, and `pay` runs again. Nothing says the first call may already have paid.

The same happens when the server stops or crashes mid-call. A key that exists so that a payment is made once lets it be made twice, without a word.

What is already right, and stays: a call that still runs keeps its key however long it runs (it says so every minute); a call that answered, a crash's `500` and a late `504` included, keeps that answer for the declared `retries answered for:` time.

## The design: the store keeps an answer for a stopped call

A first call that stops without an answer leaves, under its key, an answer of its own, kept for the declared time like any other:

```
HTTP/1.1 409 Conflict
Idempotent-Replayed: true
Corvid-Run: run-1798…

{"error": "call_stopped_part_way",
 "detail": "the first call with this key stopped before it answered, and may have done part of its work; look at what it did before you send it again with a new key",
 "run": "run-1798…"}
```

- **At once when the server knows.** When a caller leaves, the server that stops the call writes this answer as it stops it (`corvid serve` from the drop of the call's work, a built server where it stops the runner). The retry gets it at once, not after ten minutes.
- **Read from silence when the server could not.** A server that stopped or crashed writes nothing. Its calls stop saying they still run, so a retry that finds a key unanswered and silent for the wait (`UNFINISHED_AFTER_MS`) is given this answer, and the store keeps it. Today that retry runs the action again. Nothing new writes in this case: the arrival itself turns a silent key into the answer.
- **Nothing runs twice under one key.** Running the action again is the caller's choice, made by sending a new key, after looking at what the first call did. `run` names the first call's run, which its activity record (`GET /__activity`) and its trace show.
- **The same on both servers,** from one place: the answer's words and the silent-key rule live in `corvid_runtime::answered_calls`, which both servers call.

How long the silence must last before a retry is told: the wait is ten minutes today, and the saying is every minute. With this design the wait can come down to about three minutes (three missed sayings), so a crash is told sooner. That number is part of this proposal.

### A realistic program

Nothing in the source changes. The server that declared the retry window keeps declaring it:

```
server shop:
    retries answered for: 24 hours

action pay(order: Int, amount: Money) -> Receipt requires authenticated:
    charged = Card.charge(order, amount)
    return Receipt.new(order, charged)
```

A generated client that retries with the same key now gets `call_stopped_part_way` and can show "We are not sure your payment went through. Check your orders before paying again." That is better than a spinner for ten minutes and then a second charge.

## The other choice: let a keyed call's run go on

When the caller of a keyed call leaves, the call could go on to its end, and its answer be kept, so a retry gets the real answer.

- Better for the person: the retry learns whether it paid.
- Larger: a plain call would no longer belong to its caller's connection when it carries a key, on both servers. `corvid serve` would detach the call's work from the request, and a built server would let the runner finish after the connection ends. That changes a documented rule ("A plain call belongs to its caller's connection") and what a person's activity record says.
- It does not remove the need for the kept answer: a crash or a server stop still leaves a call that never answered, and its retry must still be told.

So the kept answer comes first. Letting a keyed run go on can follow as its own proposal, and would make the kept answer rarer, not wrong.

## Three tiers

- **Backend:** the store knows a call stopped. The answer it keeps names the run, so the activity record and the trace say what happened.
- **Interface:** a generated form shows the answer's words where it shows any refusal; slice 4 gives the generated clients the error by name, so an app can say what to check.
- **Agents:** an assistant calling an action over `/mcp` with a key gets the same typed error. It can read the activity of the named run before it decides, through the actions it is allowed, instead of retrying blindly.

## What changes for programs that work today

- A retry of a stopped call is answered `409 call_stopped_part_way` where today it gets `409 retry_in_progress` for ten minutes and then runs the action. That is a change in what a correct program's caller sees, so it gets its own heading in the release notes, and needs the owner's yes.
- Kept answers already in a store are read as before. A key unanswered and silent in an old store gets the new answer on its next retry.
- A new error code, `call_stopped_part_way`, joins the error reference with its meaning fixed.

## Slices

1. The store: the stopped answer, its words, the silent-key rule, the shorter wait. Unit tests with given times, including these orders:
   - **A call that finishes after its key was judged silent** (a laptop that slept, a store busy for three sayings): its real answer replaces the kept "stopped part way", so a later retry learns the truth. Only a kept stopped answer is replaced this way, never a real one.
   - **Two retries that arrive at once at a silent key:** both get the kept answer and neither runs. The judgement is made inside the arrival's one transaction, so exactly one writes the answer and both read it.
   - **Who may look at `run`:** a key is taken only by an action that needs a sign-in (a key to one that needs none is refused `400`), so the caller is always a signed-in person whose activity shows that run. The answer names the run only to that person, as any kept answer is given only to the person who sent the key.
2. Both servers write it when a caller leaves a keyed call, with one test on both that drops a caller part way and retries.
3. A test on both servers that kills the server mid-call, starts it again, and retries.
4. The error reference, the action-runs reference, the release note, and the generated clients' words.

## Not in scope

- Letting a keyed call's run go on when its caller leaves: the choice above, a later proposal.
- Undoing what a stopped call did. Nothing here undoes work; it says the work may have happened.
