# 2026-12-02: Compiled code reads the same `Failure` the interpreter does

**What shipped (failure values FV-2, [proposal](../docs/proposals/failure-values.md)).**
- **A compiled program whose `try` fallback reads the failure no longer falls back to the interpreter.** `else failure -> …` reads the same kind, call and message natively, and the `FailureValueNotNative` refusal is gone.
- **The held native outage carries what a fallback reads:**
  - the kind: from the one outage rule for a runtime error, or `Unusable` for an answer or reply that never fits;
  - the call, by its declared name;
  - the message, with every secret the trace redacts replaced.

  A cancellation holds none of these, which is how the slot tells it from an outage.
- **One read, before the clear.** The `try` expansion binds the failure through `IrOutage::Failure` just before clearing the slot, and only when the fallback reads it. The runtime builds the record through the decode plan of the native record (`corvid_outage_failure`), as `find_regex` builds a `RegexMatch`.
- **`Failure` is an ordinary record natively and `FailureKind` an ordinary sum type**, rewritten before ownership analysis as `JsonError` is (`failure_record.rs`), so field reads, `match` and reference counting need nothing new.
- **Tests:**
  - parity: a tool failure and a timeout read the same `Failure` on both tiers, and a successful call answers, all under the leak detector;
  - native: an answer that does not fit is `Unusable`, naming the tool;
  - runtime: a held outage keeps its kind, call and message;
  - the record and enum declarations match the interpreter's.

**Decision.** The runtime writes the `FailureKind` variant through `corvid_public_json::variant_json`, now the encoder's own one definition of a variant's JSON. The alternative was a second hand-written copy of the shape. That copy was tried first, got the `fields` form wrong, and the native decode caught it.

**Not the same on both tiers:** an answer that does not fit its type is `Unusable` on both, but the two tiers word its message differently, so the parity test compares the kind and the call there. Making those messages one text is filed with the roadmap's FV items.
