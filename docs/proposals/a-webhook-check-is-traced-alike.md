# A webhook delivery's check is traced alike on both servers

Market-readiness item 280. Agreed with the serve side on 2026-12-24: the
shared part and the built server's half go first, and serve's half follows
on top of them.

## What is wrong today

The shared check (`corvid_runtime::webhook_route`) emits `webhook.verified`
or `webhook.refused` on the runtime it is handed.

- `corvid serve` hands it the server's runtime, whose events reach no trace
  file, so no delivery's check is recorded at all.
- A built server records a refused delivery as a run of its own (its
  `route.request` and the refusal), and a verified one's check inside the
  run that handles it.

So an operator cannot see a forged delivery on serve, and the two servers'
traces disagree.

## The rule, for both servers

```corvid
traces:
    location: env("TRACE_DIR")
    keep: 720 hours

server payments:
    route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return "received " + body.id
```

1. **A verified delivery** is recorded in the run that handles it:
   `webhook.verified` with the route, the scheme and the provider's delivery
   id, directly after the run's `route.request` and before anything the
   handler does.
2. **A refused delivery** is not a run. Nothing in the program ran, so it
   leaves no run trace. Instead it leaves one line in the day's
   refused-delivery record in the same traces directory:
   `refused-deliveries-YYYY-MM-DD.jsonl` (the UTC date). The line is a
   `webhook.refused` event with the route, the scheme, the delivery id and
   the public error code, and nothing else.
3. **The record is bounded.** Anyone on the internet can send a delivery
   with a bad signature, so one file per refusal would let a stranger fill
   the disk. A day's file holds at most 1,000 refusals. Past that, the
   file's last line is one `webhook.refused_more` event counting the
   refusals not written one by one, and it is rewritten in place under a
   file lock, so the file stops growing. The traces directory's `keep:`
   removes a day's file once its last write is older than the keep, as it
   removes a run. The directory therefore holds at most one bounded file
   per day kept.
4. **Never the payload, never the signature.** The refused line carries
   only route, scheme, delivery id and error. The secret is never recorded,
   as before.
5. With `traces: none`, or no `traces:` block, nothing is recorded, as for
   any run. When an operator names one trace file for the run
   (`CORVID_TRACE_PATH`, which the replay and comparison tools set), a
   built server's refusal stays in that file, because there is no
   directory to keep a day's record in.

One function writes the record (`corvid_runtime::refused_deliveries`), and
the check returns what to record instead of emitting it on whichever
runtime it was handed. Each server then records a verified delivery in its
handling run and a refused one in the directory, through the same two
functions.

## Alternatives considered

- **Keep the refusal as a run of its own** (what a built server does
  today). Unbounded: each forged request is a file, kept for `keep:`.
- **One file per refusal up to a cap, then a summary file.** Needs a count
  of files on every refusal, which means reading the directory each time,
  and two servers writing at once race on the count.
- **Append to one file per day with no cap.** Grows with the attacker's
  sending rate inside a day. The cap removes that.
- **Count past the cap by appending a byte.** Still grows, if slowly.

The day file with a cap and one counted line is the only form whose size
does not depend on what a stranger sends.

## The three tiers

- Backend: the record is the evidence an operator needs to see forged or
  stale deliveries, and it cannot be turned into a disk-filling attack.
- Interface: nothing. A provider's call has no page.
- AI: an assistant reading traces through declared actions reads the same
  record; nothing new is exposed, and nothing from the payload is kept.

## Stability

`webhook.refused` keeps its name and fields. What changes is where it is
written: in the day's record instead of a run of its own on a built
server, and for the first time on serve. A trace written by an earlier
release still reads. Release note: "A refused webhook delivery is
recorded in a day's bounded record, not as a run."

## Slices

- [x] Shared part and the built server's half: the record,
  the check returning what to record, the built server recording both,
  a test that sends many bad deliveries and checks the directory stays
  bounded and never holds the payload or the signature.
- [x] Serve's half: record the verified event in the request's run and
  the refusal through the same function, and extend
  `a_verified_webhook_answers_alike_on_both_servers` to compare the two
  servers' records. Built 2026-12-24; serve's old `verify`, which
  recorded on a runtime whose events reached no trace, is removed.

Out of scope: a refusal on a route that is not `verified` (a failed
sign-in, a bad body) is unchanged.
