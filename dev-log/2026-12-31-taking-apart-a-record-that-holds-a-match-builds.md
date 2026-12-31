# Taking apart a record that holds a match builds

## What it is

Native code builds a `RegexMatch` (and the other types the runtime hands it as records) as a record of its own, rewriting every type slot before lowering with `corvid_ir::type_visit::for_each_compiled_type_mut`. A destructuring statement's slots are its value, each name's type, and each field read on the name's path; the visitor visited only the value. A name bound to a field holding a match kept its unrewritten type, and lowering stopped with "`RegexMatch` reached lowering". The visitor now visits each name's type and each step of its path.

## Decisions

- **Fix the shared visitor, not the destructuring pass.** Every rewrite that walks compiled types goes through it, so each of them now reaches the bindings, not only the match rewrite.

## Tested

On macOS: the new `destructuring_a_record_holding_a_regex_match_matches_the_interpreter`, which failed to build before the fix; the other destructuring parity tests (2); `corvid-ir`'s tests (70); `corvid-codegen-cl`'s library tests (88).

## Not tested

- A record holding a `Refused` value, taken apart; it is rewritten through the same slot.
- Linux and Windows, until the pull request's run.
