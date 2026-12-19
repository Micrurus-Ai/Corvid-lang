# A parameter left out is told it is required

Found while adding `missing` to a refused entry (readiness item 225).

## What was wrong

An action with several parameters reads one field of the input's object for each. A parameter that was not sent was read as `null`, so the refusal said "parameter `title`: expected String, found null", its entry said "must be String", and `missing` was `false`. A field left out of a record says "is required" and `missing: true`. The caller sent nothing and was told it sent the wrong type.

## What changed

`corvid_public_json::decode_parameter_every_refusal` reads one parameter from what the object holds under its name, or from nothing: a parameter that was not sent is none when it is an `Option`, and otherwise refused as "no value (the parameter is missing)", which the one writer of an entry already reads as missing. `corvid serve` reads every parameter through it.

## Runs where

`corvid serve` and a built server. The built server's half was written by the session that owns native code, in the same pull request: its typed decoder gained `native_parameter_from_json_every_refusal`, which calls the same reader, and `native_routes.rs` holds the two servers to one answer for `{"card": 3}`. The first run of the pull request failed on exactly that test while only `corvid serve` had the fix: a both-servers test caught the half-done state before it reached `main`.

## Changes what a caller reads

For a parameter left out of a JSON input: `found` is `nothing` where it was `null`, `expected` is unchanged, `detail` says "found no value (the parameter is missing)", the entry's `message` is "is required" and `missing` is `true`. For the release notes.

## Tested

- `serve_actions::an_input_the_types_refuse_is_a_400_naming_the_field`: a parameter left out. It failed before ("must be String", `null`, `false`) and passes after.
- `serve_actions`, `serve_calc_rules`, `serve_refusals_in_words`, `act_command`: 38 passed. Library tests of corvid-public-json and corvid-vm: 378 passed.

## Not tested

- An `Option` parameter left out has no new test; it is read as none, as before, and the existing tests that leave one out pass.
- The built server's half was run by its own session (the both-servers test passes with it and fails without), not here.
- An assistant's tool call over MCP, which reads its input through the same function but has no test of a parameter left out.
