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

## A request's run opens before its body is read

Market-readiness item 369, found with serve's half. Decided 2026-12-25.

**What was wrong.** A delivery whose signature checks out but whose body
then fails to decode left no run on `corvid serve`, because serve opened
a request's run only once the handler's arguments had all decoded. A
built server's runner opens its run (`route.request`) and checks the
delivery (`webhook.verified`) before the compiled code reads the path,
query or body, so it recorded the check and serve did not. The same held
on every route, not only verified ones: a refused path, query, form or
body left no run on serve and a run on a built server.

**The rule, for both servers.** A request that passes the checks made
before its handler's stage (the route's signature check and its
`requires` policy) is a run from that moment. Its run opens before
anything reads its path, query or body. A value refused from then on is
answered as before, the same status and body, and the answer names the
run in `Corvid-Run`, as a built server's does whatever it answers. The
run holds `route.request`, then `webhook.verified` on a verified route,
and nothing the handler did, because the handler never started.

**Every route, not only webhook routes.** Considered:

- *Only verified routes.* Fixes the case that was found and leaves the
  same split everywhere else: a refused body would still be a run on a
  built server and nothing on serve. Two rules for one question.
- *Every route.* One rule, and it is the one a built server already
  keeps, so only serve changes. A refused request becomes a trace file
  that was not written before. That is honest: the request reached the
  program, and a person looking up the `Corvid-Run` id a refused form
  was answered with now finds it. It is bounded as every run is, by
  `keep:`, and it is no new opening to fill a disk: a request that passes
  the policy check already made a run on serve as soon as it decoded, so
  a stranger could already make one run per request on any open route.

Every route wins. A request refused by the signature check or by its
`requires` policy is still not a run on serve, as before: the first is
in the day's record of refused deliveries, and a failed sign-in is
answered before anything of the program's is reached.

**What is recorded about the refusal itself.** Today neither server
records an event saying why the run ended: a built server's runner
prints the refusal and exits, and serve answers it. The run is
recognisable as refused because it has `route.request` and no
`RunStarted`. A named event would be stronger: one `request.refused`
host event, with the status and the public error code and never the
values sent, written by one function in `corvid_runtime` that both
servers call where they answer a refused value (serve's `plain_answers`
refusals in `run_route`; a built server's `answer_refused_text` and the
other refusals in its route runner). It needs the built server's half
in the same change, so the two servers' traces stay alike, and is filed
for that.

**Actions.** An action's call (`POST /actions/<name>`) is a route too.
A built server opens its run before it decodes the action's input
(`corvid_action_input` runs after the runner announces its run); serve
decoded the input before the run, in `answer_action`, so a refused
action input was a run on a built server only. Serve's action path
also opens its runs from durable jobs and assistant proposals, so it was
its own slice (market-readiness item 401, decided 2026-12-25):

- `answer_action` opens the call's run with the same `open_request_run`
  once the grant or the `requires` policy lets the caller in, the point a
  built server announces its run, and decodes the input after it. Every
  answer from there on names the run, a refusal or a kept answer given
  again included.
- The run is handed to where the action runs (`run_with`, which builds
  the handler's runtime on it with `runtime_in_run`), so one call is one
  run. The call's `action` event is recorded in that run, after
  `route.request`, where a built server records it; serve used to record
  it outside the run.
- A `Prefer: respond-async` call's transient run is the call's one run.
  A durable action's receipt request is a run of its own (it read the
  input) and each run of its job is another, as before. Run receipts are
  serve's only, so no second server constrains this.
- Calls with no request of their own before the run (an assistant's
  call through `/mcp`, its confirmed call, a durable job's run) open it
  where they did.

**Every refusal of an action call says why** (readiness item 411,
decided 2026-12-25). Once an action call's run is open, every refusal
given before the action runs ends that run with `request.refused`, its
status and public error code, not only a 400 from reading the input: a
media type no action reads (415), a plain call to a durable action
(409), and each refusal of a keyed call (400 retries not declared, a
key on an action anyone may call, a key that is not one, a key on a
stream; 422 a key reused for another input; 409 a retry while the first
still runs). A kept answer given again is not a refusal, whatever its
status, and a store that failed (500) is not one either. Serve records
them all through the one `refused_in_run`, which records any 4xx answer.
A built server records the 400s its runner answers through
`answer_refused_text` (retries not declared, a key on a stream, a
refused input); the refusals it answers through `answer_envelope` (415,
and the store's refusals of a keyed call) are its open half.

**Every refusal of a route says why** (readiness item 429, decided
2026-12-25). The same rule holds for a declared route: every refusal it
answers inside the request's run, before the handler starts, ends the
run with `request.refused`, whatever its status. On serve the route's
call site in `run_route` now sends every answer given before the handler
started through the same `refused_in_run`, which records only a 4xx. What
that adds today is a form sent in another media type (415); a route's
other refusals in the run (path, query, form, body, upload) are 400s and
were recorded already. Where each server answers them:

- A body over the server's limit (413) is answered before the request
  reaches its route, on both servers: serve's body reader refuses it
  before `run_route` is called, and a built server's front checks the
  declared length before it matches a route. It is no run on either
  server, and stays so: the limit is the server's, not the route's, and a
  built server answers it the same way for a path no route declares.
- A form sent in another media type (415) is answered inside the run on
  serve (`answer_in_run`), so it is recorded there. A built server's
  front answers it before it starts the route's runner
  (`build/server_render.rs`, `handle_app`), so there it names no run and
  records none. Its half is to let the runner answer it inside the run,
  as an action's 415 is answered in `action_endpoint_exports::input`.
- An upload's refusals (too large, a media type the format does not
  accept) are 400s answered by the shared `upload_reading` reader inside
  the run on both servers, and were recorded already.

**Stability.** A program's answers do not change. What changes is that
`corvid serve` writes a trace for a request refused before its handler,
as a built server already does. Release note: "`corvid serve` records a
request whose path, query or body is refused as a run, as a built server
does."

- [x] Serve opens a declared route's run before it reads the request
  (`open_request_run` in `run_route`). Held by
  `a_refused_request_is_a_run_on_both_servers` and by
  `a_verified_webhook_answers_alike_on_both_servers`, which sends a
  signed delivery whose body does not decode.
- [x] Both servers record why a refused run ended (`request.refused`)
  for a 400, in one change with the built server's half (#1306).
- [x] Serve opens an action call's run before it decodes the input
  (#1305).
- [ ] A built server records every refusal of an action call: the 415
  and the keyed-call refusals its runner answers through
  `answer_envelope`. Serve records them (item 411); held by
  `every_refused_action_call_says_why_in_its_run`, which marks them
  open on the built side.
- [ ] A built server answers a form route's 415 inside the request's run
  and records it. Serve records it (item 429); held by
  `a_routes_every_refusal_says_why_in_its_run`, which marks it open on
  the built side in `BUILT_ANSWERS_BEFORE_ITS_RUN`.
