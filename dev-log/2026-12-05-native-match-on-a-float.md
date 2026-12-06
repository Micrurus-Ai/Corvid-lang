### A native `match` on a `Float`

**The gap.** `match score: 0.5 -> ...` on a `Float`, plain or grounded, was refused by name in native code and ran on the interpreter.

**What was built.** A `Float` literal arm is compared with the subject by IEEE equality, the comparison `==` makes: `0.0` matches `-0.0`, and nothing matches NaN. The interpreter compares the same way. A grounded `Float` is read out of its heap value with no reference taken, as a grounded whole number is, and a name an arm binds is the grounded value.

**Found and fixed on the way: three lists that had to agree.** Which subjects a native `match` accepts was written in `supports_match`, again inside the match lowering, and again in the driver's native-ability scan. Adding `Float` to one left the other two refusing it. The lowering and the scan now ask `supports_match` for the subject and the patterns, and keep only the question that is theirs: whether an `Option` or a `Result` is one native code lays out. A fourth place, the list of grounded-number uses, refused a `match` on a grounded `Float` outright; that refusal is removed.

**Three tiers.** Backend: thresholds and scores are matched in a built binary. AI: a model's grounded score can be matched natively and keeps its sources in the bound name. UI: nothing new.

**Alternatives.** Comparing by bits was rejected: `0.0` and `-0.0` would stop matching, unlike `==` and unlike the interpreter.

**Not in scope, filed.** `Decimal` and duration literal arms natively.

**Proof.** A parity test runs a `Float` match with a zero, a computed half, a negative literal and a fallthrough on both tiers and they agree. A native binary matches a grounded `Float` from a prompt, with every allocation released.
