# A secret inside a longer value is replaced

Readiness 461 and 463 (both found by #1348).

## What changed

- A trace replaces each environment secret (`*_KEY`, `*_TOKEN`, `*_SECRET`, `*_PASSWORD`) inside
  every string of every event: a tool argument such as `"Bearer <key>"`, a URL's query, JSON
  written into a string, a map key, a host event's payload, an approval's reason. Before, a tool
  or agent argument, a tool or prompt result and a host event's payload were replaced only when
  the whole string was the secret, and events with no rule of their own (an approval scope
  violation's reason, for one) were not replaced at all.
- One place does it for every kind of event: the trace writer (`JsonlTraceWriter::append`) takes
  the trace's `RedactionSet` and rewrites any line that holds a secret. The per-event match in
  `Tracer::apply_redaction`, one arm per event kind, is gone. The `Recorder`, which wrote the
  schema header, seed and clock reads and host events straight to the file without any
  redaction, now goes through the same path with its tracer's set.
- Replay compares a live call with its record in the form the record holds
  (`ReplaySource` redacts the live arguments, rendered prompt, result and error with the
  environment's secrets before comparing). Without this, a run that passed `"Bearer " + key` to a
  tool would no longer replay, because its record now holds `"Bearer <redacted>"`. #1348 had
  already started this for a rendered prompt with a secret in it, which therefore stopped
  replaying; that is fixed too. A divergence message no longer prints the live call's secret.
- A value shorter than 6 characters is not treated as a secret (`MIN_SECRET_LEN`), which is 463:
  `FEATURE_KEY=1` no longer turns every `1` in a trace into `<redacted>`.
- `RevealedToolArguments::scrub_json` (the records of a `Secret` tool argument) now uses the same
  walk over a JSON value as the trace (`redact::replace_within_value`), so there is one walk.

## Decisions

- **Rewrite at the writer, from the serialized line.** The writer serializes each event anyway.
  The secrets' JSON-escaped forms are searched for in that line with one Aho-Corasick pass (the
  crate was already in the lock file through `regex`; now a direct dependency of
  `corvid-runtime`). Only a line that holds a secret is turned into a JSON value, has its strings
  rewritten and is written from that value. The common case costs one search of a line already
  built; an empty set costs nothing. The rewritten value is written as it is, never read back into
  a `TraceEvent`, so a secret inside a field the event's type reads strictly cannot make the event
  fail to write.
- **Why not keep a rule per event kind.** Each new event kind had to remember to add one, and
  several never did. Every string of every event is the only rule that cannot be forgotten.
- **Why replay redacts the live side, not the record.** The record cannot hold the secret. The
  replaying run reads the same environment, so redacting its live values with the same set makes
  both sides the same form; this is how a `Secret` argument already replays (`secret_arguments`).
  A replay in an environment where the secret changed diverges, as it should.
- **A substituted result keeps `<redacted>`.** A tool result that held a secret inside a longer
  string is served on replay as recorded, with `<redacted>` in it. The trace cannot hold the
  value, so there is nothing else to serve. A `Secret` argument's echoed result warns when
  replayed (`scrubbed_results`); an environment secret's does not yet. Filed below.
- **The minimum is 6 characters.** GitLab will not mask a variable shorter than 8 characters, and
  other CI systems skip very short values for the same reason: replacing a short value everywhere
  it appears destroys the log and protects nothing. A value of 5 characters or fewer is guessable
  in moments, so hiding it gives no protection, while replacing it would corrupt a trace's
  numbers and words and, now that replay compares redacted forms, make replays wrong. 6 rather
  than 8 keeps short passwords such as a 7-character one replaced. The same minimum applies to a
  value added by hand (`RedactionSet::add`). It does not apply to a `Secret` value's own records,
  which are replaced whatever their length, because the program declared them secret.
- **Three tiers.** The interface and an assistant read traces through `corvid observe`, the
  inspector and the trace tools; all of them read the file this writer produces, so none of them
  can show the secret. The built program's tracer is the same `Tracer` (`tokio_handle.rs` opens
  it with `Tracer::open_path`), so a native run's trace is covered by the same code with no
  change to the native bridge.

## Found

- The `Recorder` wrote host events, the schema header and seed and clock reads without
  redaction. A host event's payload is free-form. Fixed here.
- A replay divergence message printed the live call's arguments as they were, secrets included.
  Fixed here, for every call kind replay compares.
- Open: a substituted tool or prompt result whose record had an environment secret replaced is
  served without a warning, where a `Secret` argument's echoed result warns. Replay could note
  each such substitution as `scrubbed_results` does.

## Tested

- `corvid-runtime`: new unit tests for a secret inside a longer argument, a JSON text, every
  event kind written through the tracer (tool call, tool result, host event, approval scope
  violation), a JSON-escaped secret found in a serialized line, borrowed arguments when nothing
  is held, and the 6-character minimum.
- `corvid-vm`: `a_secret_inside_a_longer_text_is_replaced_in_the_trace_and_replays` runs a
  program on the interpreter that passes `"Bearer " + token` to a tool and gets the token back
  inside a tool's JSON text, with a made-up `CORVID_VM_WITHIN_API_KEY` set in the test. The trace
  holds no copy, and the trace replays.
- With the source changes reverted, the `corvid-vm` test failed on its first check (the trace held
  the secret); with them, it passes.
- `cargo test -p corvid-runtime --lib`: 1056 passed. `cargo test -p corvid-vm --lib`: 346 passed.
  `cargo test -p corvid-trace-schema --lib`: 7 passed. `corvid-driver` `secret_values`,
  `executing_secrets_cache_through_driver` and `webhook_verification`: all passed.

## Not tested

- No built-program (native) trace test was run. The native tier opens the same `Tracer`, so the
  same writer replaces the secret, but no test here builds a program that passes a secret inside
  a longer tool argument. The `corvid-codegen-cl`, `corvid-cli`, `corvid-shadow-daemon` and
  `corvid-differential-verify` suites were not run locally; CI runs them.
- The cost was reasoned about, not measured: no benchmark was run.
