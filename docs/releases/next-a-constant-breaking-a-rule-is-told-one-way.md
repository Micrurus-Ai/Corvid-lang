# A constant that breaks a rule says the rule's own words

This page is the record the next release's notes copy under its own heading, because the words of two compile errors changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

- **E0402, a constant given to a field outside its rule**, says the rule's `else` words when the rule has them. For `count: Int where between(1, 9) else "Order 1 to 9"` and the value `10`:
  - before: "`Order.count` must be between(1, 9), but this value is 10"
  - now: "`Order.count`: Order 1 to 9 (this value is 10, which `between(1, 9)` refuses)"
- **E0406, a constant argument outside its parameter's rule**, the same. For `limit: Int where between(1, 50) else "Ask for 1 to 50"` in a call to `limited` with `500`:
  - before: "`limit` is 500, outside `between(1, 50)`, in this call to `limited`"
  - now: "`limit`: Ask for 1 to 50 (this value is 500, which `between(1, 50)` refuses, in this call to `limited`)"
- **E0269, a constant call that can never succeed**, quotes a string literal in the call with its own spaces: `order("   ", 5)` had been quoted `order(" ", 5)`.

A rule without `else` words is told as before. These are the sentences a run stops with, and the sentence E0269 already gave for a constant call that builds the same value.

## Who is affected

A tool or test that reads the message of E0402 or E0406 for a rule with `else` words, or the quoted call in E0269 when it holds text with repeated spaces.

## What to do

Read the new words. The error codes, where each error points, and what is accepted or refused are unchanged.
