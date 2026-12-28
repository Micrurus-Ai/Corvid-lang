# 2026-12-28: a refused `match` says which one, and why

Readiness item 732, found by Desktop with 651.

**What changed.** Code generation refused a `match` with two bare sentences, "this match requires the interpreter" and "this pattern requires the interpreter". The driver's check already explained the same refusal in the author's terms (`result_match::why_not_native`), and it carried its own words for the case where the arms are fine and the value is one native code does not lay out.
- Both sides now call one function, `result_match::match_refusal`, so the check and code generation cannot drift apart.
- A pattern that `supports_match` accepts on its own, but that code generation does not test against the value's type, is refused by `result_match::pattern_refusal`. That refusal names the pattern and the type.
- Code generation names types with `display_name()`, as its other refusals already do. It has no table of written types, so a struct may be named `struct` where the check would name it. The check refuses first, so that only matters on a path that is already a bug.

**Three tiers.** This is a compiler message, so it touches the backend tier only. The check and code generation now share one sentence, which is what a coding assistant reading `corvid check --native` would quote.

**Tested.**
- New test: `crates/corvid-codegen-cl/tests/match_refusal_words.rs` compiles a `match` on a `List<Int>` straight through code generation, without the check in front. It asks that the refusal name the `match` and equal the check's words. It fails with the old sentence and passes now.
- The codegen lib, driver lib and CLI native-check tests were run; see the PR.

**Not tested.** The pattern refusal has no test that reaches it. No program that type-checks gets a pattern past `supports_match` that code generation then refuses, which is why it is the last arm of the `match`.
