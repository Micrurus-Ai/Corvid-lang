# One ownership path in native code

**Date:** 2026-12-17

## What changed

Native code had two ways of deciding when a counted value is let go. The
ownership pass works it out from the whole program and writes each keep and
each drop into the IR. The older path, kept behind `CORVID_DUP_DROP_PASS=0`
for comparison, released values at scattered places in lowering. The older
path refused `parallel:` and fan-outs, so 18 parity tests failed there and a
run of the suite on it was never green.

The older path and its switch are removed:

- every `if !runtime.dup_drop_enabled` branch in lowering (statements,
  `parallel:`, streaming, the entry point, agents, operands, callbacks,
  binary operators);
- `dup_drop_pass_enabled()` and the `dup_drop_enabled` field;
- the `|dup-drop=` part of `corvid run`'s native cache key, and its test;
- the per-argument "is counted" list the entry, route and job callers built
  only for the older path.

`tests/dup_drop_pipeline.rs` now runs its four programs on the one path,
including the Decimal invoice loop that caught the older path reading freed
memory.

## Why remove rather than mark the tests as not applying

Two ways of doing the same thing is the drift the single-source rule names.
The older path had no user: it was never documented, a built program could
not choose it, and the ownership pass has been the default across every
parity fixture. Keeping it meant every new native feature either carried a
second, untested release scheme or refused on it.

## Found and filed

The scope stack that lowering threads through about 225 places is now
written and never read: the older path was its only reader. Removing it is
a pure removal, filed on the backend and AI roadmap to do once the open
pull requests on lowering have landed, so it does not collide with them.

## Tested

See the pull request for the run: `cargo check --workspace --all-targets`
with no warnings, the codegen library tests, `dup_drop_pipeline`,
`loop_ownership`, the driver's cache tests, the full parity suite, and the
corpus.

## Not tested

No learnings entry: nothing a user writes or sees changes. Nothing under
`corvid serve` changes.
