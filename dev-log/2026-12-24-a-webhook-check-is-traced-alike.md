# A webhook delivery's check is traced alike: shared part and the built server's half

Market-readiness item 280. Proposal: `docs/proposals/a-webhook-check-is-traced-alike.md`.
The serve side agreed to the order (shared part and built half first) and set two conditions:
refused records must be bounded, since anyone can send a forged delivery, and a refused record
must never hold the payload or the signature.

## What changed

- `corvid_runtime::refused_deliveries` is the one writer of the day's record of refused
  deliveries: `refused-deliveries-YYYY-MM-DD.jsonl` in the traces directory, a trace file with a
  header and one `webhook.refused` line per refusal (route, scheme, delivery id, error). Past
  1,000 a day, the last line is one `webhook.refused_more` count, rewritten in place under the
  file's lock, so the file stops growing. `keep:` sweeps it as it sweeps a run.
- `RouteWebhook::check` returns what to record and records nothing. `VerifiedDelivery::record`
  writes `webhook.verified` in the handling run. `RouteWebhook::verify` keeps serve's present
  behavior on top of `check`, so nothing under `corvid serve` changes until its half.
- The built route runner records the check through those functions. A refused delivery goes to
  the day's record and its own run trace is removed (it is not a run). Under an operator's
  `CORVID_TRACE_PATH`, which names one file and no directory, the refusal stays in that file.
- The signing secret is read without a `std.secrets.read` event. It is the server's
  configuration: serve reads it once at startup outside any run, and the built runner, which
  loads it per delivery, put a secret read into every webhook run, so the two servers' runs
  could never match.

## Decisions

- A day file with a cap and one counted line, over a file per refusal (unbounded), a file per
  refusal up to a cap (reads the directory on every refusal, races on the count) or an uncapped
  day file (grows with the sender's rate). Only the chosen form has a size that does not depend
  on what a stranger sends.
- The record is a valid trace (header first), so trace tools read it.

## Found and strengthened

- The backend guide still said native code refuses a verified route; a built server has served
  them since 2026-12-22. Fixed in the guide.

## Tested

- Unit: `refused_deliveries` (3): cap then one counting line, growth past the cap only by the
  count's digits, payload keys exactly route/scheme/delivery id/error, one file per day.
- `a_refused_webhook_delivery_is_recorded_in_a_bounded_day_record`: a built server, one genuine
  delivery and 1,040 forged ones. One run trace (the genuine one, `route.request` then
  `webhook.verified`), one day record with 1,000 refusals and a count of 40, no payload,
  signature or secret in it.
- `a_verified_webhook_answers_alike_on_both_servers` (2), `serve_webhooks` (4), corvid-runtime
  library tests (987), `cargo check --workspace --all-targets`.

## Not tested

- Serve's half is not built, so the two servers' records are not compared yet. Rule 21: the
  feature is not done until serve records the same way.
- Two route runners writing the same day's file at the same moment is covered by the file lock,
  not by a test that races them.
- Windows: the file lock and in-place rewrite run there by the standard library, but no Windows
  run happened before the push.
