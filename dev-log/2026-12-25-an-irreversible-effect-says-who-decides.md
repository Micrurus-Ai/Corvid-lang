# An irreversible effect says who decides

Market-readiness item 91. Design: [an irreversible effect says who decides](../docs/proposals/an-irreversible-effect-says-who-decides.md), which carries out slice 1 of [#867's proposal](../docs/proposals/irreversible-effects-and-approval.md).

## What was missing

An effect declared `reversible: false` asked nobody by itself. Approval came only from `dangerous` on a tool or from a `trust:` tier on the effect, so a tool whose effect could not be undone (sending money, deleting data) could be called by an agent with no `approve`, and the source could not say whether that was meant.

## What changed

- `irreversible_effect_leaves_trust_unsaid` in `crates/corvid-types/src/effects/trust.rs`: the one rule. `reversible: false` and no `trust:` line.
- `check_irreversible_effect_says_who_decides` in `checker/effect_decl.rs` warns `W0104` at each such declaration in the checked file, used or not.
- `W0104` (`TypeWarningKind::IrreversibleEffectWithoutTrust`) is in `STOPS_COMPILING`, so `corvid upgrade check` lists it. `docs/reference/errors.md` regenerated.
- Repository programs that declared such an effect now write a tier (list below). The book's effects chapter states the rule; release note `docs/releases/next-an-irreversible-effect-says-who-decides.md`.

## Decisions

- **Declare, never default.** Treating a missing tier as `human_required` would be a default the author did not choose, would change what correct programs do (owner approval needed under docs/stability.md), and would push authors to drop `reversible: false`. A written `trust:` line keeps the decision next to the consequence. This is the decision #867 recorded; item 91 builds it.
- **At the declaration, not the call.** An `approve` at today's one call does not cover the next tool written against the effect, so `approve` does not silence `W0104`.
- **Warning first.** Such programs compiled with no warning, so `W0104` is a warning for two releases and six months; the earliest it becomes an error is a release on or after 2027-06-25. `corvid fmt` does not insert a tier: choosing one is the point.
- **No runtime change.** A written tier is already enforced alike by both engines (`E0109` at compile time, `approve` at run time), and `corvid build` runs the same checker as `corvid check`.

## Programs affected

All given a tier, none changes behaviour: `tests/corpus/reversible_string.cor`, `crates/corvid-cli/tests/fixtures/http_relay.cor`, `docs/internals/effect-spec/counterexamples/composition/and_with_or.cor`, the sources in `crates/corvid-driver/tests/{connector_any_host,connector_uploads,undo_reversibility}.rs`, the reversibility seed in `crates/corvid-driver/src/adversarial.rs`, and the `docs/book/04-syntax.md` email example (`trust: autonomous`); the `grammar_drift.rs` example whose tool is already `dangerous` (`trust: human_required`). No example, recipe or std program declared one.

## Found

- **Built-in irreversible effects carry no tier.** `io_write`, `http_egress_post` and `db_egress_write` are registered with `reversible: false` and no trust, so the standard library's writes are not covered by this rule. Filed for the readiness list as 511.

## Tested

See the pull request; recorded below when it ran.
