# `corvid serve` traces a webhook check alike: serve's half

Market-readiness item 280. Proposal: `docs/proposals/a-webhook-check-is-traced-alike.md`. The
shared part and the built server's half came first (#1245); this is serve's half.

## What changed

- Serve checks a delivery with `RouteWebhook::check`, which records nothing. A verified delivery
  is held until the request's run exists, then `VerifiedDelivery::record` writes
  `webhook.verified` on that run, directly after `route.request` and before the handler.
- A refused delivery is recorded by `RequestTraces::record_refused_delivery`, which calls
  `corvid_runtime::refused_deliveries::record` on the traces directory with the interpreter's
  writer name: one line in the day's bounded record, no run. With `traces: none` nothing is
  recorded, as for any request.
- `RouteWebhook::verify`, kept only for serve, is deleted. It recorded both outcomes on serve's
  process runtime, whose events reach no trace file, so serve recorded no delivery at all.
- What serve answers the sender is unchanged; the alike test still holds it equal to a built
  server's answers.

## Decisions

- The verified event is recorded after the body is read and the run opened, not at the check,
  because serve opens a request's run only once the handler's arguments are ready. Nothing is
  recorded between the two, so the check is still the run's first event after its request.
- A write failure on the day's record is said on standard error and the delivery is still
  refused 401, as a built server does.

## Found on the way

- New finding (filed for the readiness list): a verified delivery whose signature checks out
  but whose body then fails to decode leaves no run on serve, because serve opens the run only
  after the body is decoded; a built server's runner checks the delivery inside its run before
  it decodes the body, so it records the check (read from its route runner, not run). The two
  servers' traces differ there. Stronger: open the request's
  run before the body is read, on every route, so a refused body is recorded alike.
- The day's record of refused deliveries is written with blocking file work inside serve's
  request task, under a file lock. It is short, and serve's other trace writes are blocking
  too, so it is left as is.

## Tested

- `a_verified_webhook_answers_alike_on_both_servers` now compares what each server records:
  each run starts `route.request`, `webhook.verified`, and the day's record holds the same
  refused lines (route, scheme, delivery id, error) in the same order. Its run before the change
  does not count: serve's source was edited while that run was still building, and it passed,
  so it may have built the changed serve. It was not run again on the old code. The serve test
  below covers the same failure and was seen failing.
- `a_refused_webhook_delivery_is_recorded_in_a_bounded_day_record` runs on serve too, with the
  same 1,040 forged deliveries: one bounded day file, one run for the genuine delivery, no
  payload, signature or secret. Seen failing before the change ("one record for the day", left 0).
- The bound itself is held by the unit tests in `corvid_runtime::refused_deliveries`.
