# A missing key in a map compound says so

Filed on the backend list by the session that owns native code while building `+=` on a map's `Decimal` value: the two engines stop with different words when a compound assignment names a key the map does not hold, for an `Int` value too.

## What was wrong

`counts["cy"] += 1` on a map with no `cy` stopped the interpreter with "type mismatch: expected `an existing key for compound assignment`, got `missing key `"cy"``". Nothing is mistyped: the key is not there. Native code said "compound assignment requires an existing map key: missing key `cy`", in other words and with the key shown differently.

## What changed

The interpreter has an error of its own for it, `MissingMapKey`, and says:

> the map has no key "cy" to change: set it first, with `map[key] = value`

It is not an outage (`try` does not catch it), and a call folded at compile time treats it as it treats an index out of bounds. The same kind is used where an assignment goes through a map's key, though the checker already refuses every such path (reading `m[k]` is an `Option`), so only the compound assignment reaches it from a program.

## Runs where

The interpreter and native code, in one sentence written once: `corvid_runtime::missing_map_key::sentence`, which the interpreter's error and native code's stop both call. The native half is in the same pull request (`2026-12-21-a-missing-key-stops-native-code-in-the-interpreters-words.md`), with a test that holds both engines to the whole sentence for an `Int` key and a text key that contains a quote. On the way, the two identical copies in the interpreter of how text is shown in quotes became one function in the runtime, which a built program uses too.

## Tested

- `a_missing_key_in_a_map_compound.rs`: the sentence, the key, and that it is not called a type mismatch. Passed.
- `place_assignment_e2e`, `builtin_methods_e2e`: 28 passed with it. The interpreter crate's unit tests: 332 passed. `cargo check --workspace --all-targets`: clean.

## Not tested

- The test was written before the change but first run after it, so it was not seen failing. The old sentence is the one in the code that was replaced.
- A second test, for assigning through a missing key, was written and removed: the checker refuses that program, so it could not reach the interpreter.
- The native half was run by its own session, not here. It reports that ten tests of the library catalog fail when run in parallel on its machine and pass one at a time, and did not check whether that is so without this change; the pull request's run is what says.
