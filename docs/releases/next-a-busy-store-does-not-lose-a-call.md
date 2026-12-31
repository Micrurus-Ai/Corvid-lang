# A busy store does not refuse a write that could wait, and says so when it cannot

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**Writes made at the same moment are no longer refused with "database is locked".** Corvid keeps its own records (the activity history, the approval queue, held requests, durable jobs) in SQLite files under the data directory. On a built server every request is a process with its own connection to those files, and two servers can share one data directory. Four of those stores began some writes by reading first. When another connection was writing at that moment, SQLite refused the write at once, without waiting, and the request failed with "database is locked":

| store | what was refused |
| --- | --- |
| activity history | adding a run's cost to a call; ending the requests waiting under a revoked grant |
| approval queue | asking for an approval for a request (the step that joins the same request already waiting) |
| held requests | holding a request for approval; dropping one |
| durable jobs | recording a job's loop usage; an approval decision on a job; a stall check; recording a lost lease |

Each such write now takes its turn before it reads, and waits up to five seconds for another writer to finish.

- **Before:** in a test that wrote one store from eight connections at once, between 4 and 84 of 96 writes were refused, in every one of 20 runs, in each of the four stores.
- **Now:** none is refused, in 200 runs of the same test beside a build.

**What to do:** nothing.

## What a correct program sees

**A call with an `Idempotency-Key` that finds the store of kept answers busy for more than five seconds is answered `503 store_busy`,** on `corvid serve` and on a built server:

```text
503 {"error": "store_busy", "detail": "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`"}
```

The action did not run and nothing was kept, so the same call with the same key is safe to send again.

| | before | now |
| --- | --- | --- |
| a keyed call when the store stays busy past the wait | `500 store_failed`, "database is locked" | `503 store_busy`, with the sentence above |
| an answer to keep when the store is busy | offered once, for five seconds | offered six times, five seconds each |

It takes a disk that stalls for more than five seconds, a process that holds the store that long, or more keyed calls arriving at once than the disk can write in five seconds. It was seen on a test machine whose disk stalled for about thirteen seconds, and on a loaded machine when 32 calls arrived at the same moment.

**Who is affected:** a client that treats `500 store_failed` from a keyed call as "the store was busy". It now gets `503 store_busy` for that case; `500 store_failed` remains for every other failure of the store.

**What to do:** on `503 store_busy`, send the call again with the same `Idempotency-Key`.

## What did not change

- The stores stay single SQLite files with SQLite's rollback journal. No write-ahead log was turned on, so there are no new files beside a store, and copying a store's file while no server is writing it is still a complete copy.
- When an answer still cannot be kept after six tries, the server prints "an answer could not be kept for retries" and answers the caller as before. The key then reads as still running (`409 retry_in_progress`) for ten minutes, after which a retry runs the action again.
- A store other than the kept answers that stays busy past its five seconds still fails the request with SQLite's words, "database is locked".
