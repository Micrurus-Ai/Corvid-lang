# A shadow replay never writes a secret

Readiness 457 (found by #1342).

## What changed

- Every tracer now starts out replacing the values of the process's `*_KEY`, `*_TOKEN`,
  `*_SECRET` and `*_PASSWORD` variables (`RedactionSet::from_env`). `Tracer::open_path`, and so
  `Tracer::open`, set it; before, they started with no redaction and each caller had to ask.
  Only `corvid run` and a built program asked. `Tracer::null` does the same, because a fallback's
  `failure.message` reads `redact_text` whether or not a trace is kept.
- So these traces, which wrote secrets as they were given, now replace them:
  - the shadow daemon's interpreter tier (`InterpreterShadowExecutor::build_runtime`), which had
    asked for `RedactionSet::empty()` outright;
  - `corvid serve`'s per-run traces (`TraceDirectory::open_run`);
  - a `@replayable` job's trace (`corvid-vm` `jobs.rs`);
  - `corvid test` and the other checks built on `source_runtime`;
  - `RuntimeBuilder::trace_to`, which the trace tools' fresh runs (`trace_fresh`) use;
  - the differential verifier's interpreter trace.
- The calls that asked for it by hand (`corvid run`'s `interpreter_runtime`, and both places in a
  built program's `build_tracer_from_env_or_default`) are removed, so there is one place that
  decides it.
- Found by the new test: even a redacting tracer wrote a secret that a prompt's text embedded.
  A rendered prompt was redacted only when the whole prompt was the secret. It is now replaced
  within the text, as a URL is, and so is a run's error message (`RunCompleted.error`), which
  was not redacted at all.
- Every alert the shadow daemon writes to its log or sends to a sink is redacted the same way
  (`Alert::redacted`): the error alert, which quoted the runtime error as it was, and the analysis
  alerts, which quote recorded and shadow outputs. A new `RedactionSet::redact_within_value`
  replaces a secret inside any string or key of a JSON value.

## Decisions

- The default lives in the tracer's constructor, not in `replay_runtime_builder`. The tracer is
  supplied by each caller, so a builder setting could not reach `corvid serve`, jobs or tests, and
  a new way of opening a trace would have to remember it again. A caller that truly wants no
  redaction still says so with `with_redaction(RedactionSet::empty())`, as the new test does to
  make a recording that carries the secret.
- Replacing an environment secret is a safety refusal, not a policy with several reasonable
  values, so it is not something the source declares.

## Found

- `RedactionSet::empty()` in non-test code, each looked at:
  - `crates/corvid-shadow-daemon/src/replay_pool/executors.rs` (shadow interpreter tier): the gap.
    Fixed.
  - `crates/corvid-runtime/src/tracing.rs`, `Tracer::open_path`: the same gap at its root, reached
    by `corvid serve`, jobs, `corvid test`, `trace_to` and the verifier. Fixed.
  - `crates/corvid-runtime/src/tracing.rs`, `Tracer::null`: writes no file, but `redact_text`
    feeds a fallback's `failure.message`, a value a program can print. Fixed.
  - `RedactionSet::empty()` itself in `redact.rs`: the constructor. The other uses there and in
    `tracing.rs` are inside `#[cfg(test)]`. Safe.
- Not fixed, filed for the list: a tool argument, agent argument or result that holds a secret
  inside a longer string (`"Bearer <secret>"`) is still written, because values are redacted only
  when the whole string is the secret. Replacing within every value would change what replay
  compares, and needs the short-value problem below solved first.
- Not fixed, filed for the list: an environment variable with a short value (such as `FEATURE_KEY=1`)
  is "redacted" wherever that text appears, inside URLs and error details too. A minimum length,
  or redacting only values that look like secrets, would keep traces readable without letting a
  real secret through. This was already true of `corvid run`; it now reaches more traces.

## Tested

- New `crates/corvid-shadow-daemon/tests/shadow_replay_redacts_secrets.rs`, with a made-up
  `EXAMPLE_API_KEY=fake-secret-value-123` set in the test's own environment:
  - an interpreter shadow replay of a recording that carries the secret, passed to a prompt,
    writes no copy of it into the shadow trace and shows `<redacted>` where it was;
  - a runtime error quoting the secret reaches neither the sent alert nor the alert log;
  - an invariant alert quoting an output that holds the secret carries no copy of it.
- New unit tests in `corvid-runtime`: `redact_within_value_removes_a_secret_inside_any_string_or_key`,
  `a_rendered_prompt_and_a_run_error_are_redacted_within_the_text`, and
  `an_opened_tracer_redacts_the_environments_secrets` (a tracer opened with nothing named, and
  `Tracer::null`'s `redact_text`).
- See the pull request for what ran before and after the change.
