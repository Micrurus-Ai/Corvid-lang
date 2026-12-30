# A choice between two values is named as it is written

Found by one of the AI testers on nightly-2026-12-30-807e568: `corvid check --native` refused `a if e.repaid else b` as "a `match` on `Bool` whose `a literal` arm calls a method in its body". The source has no `match`. The parser writes `a if condition else b` as a `match` on the condition with a `true` and a `false` arm. The syntax tree marks which form it was, but the IR does not carry the mark.

## What changed

`result_match::why_not_native` now names a `match` on a `Bool` whose arms are only `true`, `false` or `_`, with no guard, in words true of both forms. The side is named by when it is chosen, not by its pattern:

```text
a choice between two values (`a if condition else b`, or a `match` on a `Bool`) where the value when it is true calls a method, which native code does not run there yet
```

The check and the code generator both call this one function, so both say it.

## Alternatives

Carrying the syntax tree's mark into `IrExprKind::Match` would let the words name the form exactly. That means 41 match sites in six crates, days before launch with several branches open. Desktop, whose area the IR is, asked for words true of both forms instead. If the mark is ever needed for more than a sentence, it is added then.

## Tested

- `crates/corvid-codegen-cl/tests/match_refusal_words.rs::a_refused_choice_between_two_values_is_named_as_either_form_is_written` covers `xs.contains(1) if wide else false`, and a `match` on a `Bool` with `true` and `_` arms. Both the check and the code generator give the same words. It failed without the change, giving the tester's words, and passes with it.
- `corvid-codegen-cl --lib`; `corvid-driver --lib native_ability`. No other test or page held the old words.

## Still open

The narrowing itself: native code runs only some methods in a `match` arm or a branch of `a if c else b`. It will be filed on the market-readiness list as its own item.
