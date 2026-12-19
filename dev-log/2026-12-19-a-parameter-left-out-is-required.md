# A parameter left out is told it is required

Found while adding `missing` to a refused entry (readiness item 225).

## What was wrong

An action with several parameters reads one field of the input's object for each. A parameter that was not sent was read as `null`, so the refusal said "parameter `title`: expected String, found null", its entry said "must be String", and `missing` was `false`. A field left out of a record says "is required" and `missing: true`. The caller sent nothing and was told it sent the wrong type.

## What changed

`corvid_public_json::decode_parameter_every_refusal` reads one parameter from what the object holds under its name, or from nothing: a parameter that was not sent is none when it is an `Option`, and otherwise refused as "no value (the parameter is missing)", which the one writer of an entry already reads as missing. `corvid serve` reads every parameter through it.

## Runs where

`corvid serve`. **A built server still reads a parameter left out as `null`**: its loop is in native code's area, the function is where it can call it, and its session swaps the one line next. Until then the two servers word this refusal differently.

## Changes what a caller reads

For a parameter left out of a JSON input: `found` is `nothing` where it was `null`, `expected` is unchanged, `detail` says "found no value (the parameter is missing)", the entry's `message` is "is required" and `missing` is `true`. For the release notes.

## Tested

- `serve_actions::an_input_the_types_refuse_is_a_400_naming_the_field`: a parameter left out. It failed before ("must be String", `null`, `false`) and passes after.
- `serve_actions`, `serve_calc_rules`, `serve_refusals_in_words`, `act_command`: 38 passed. Library tests of corvid-public-json and corvid-vm: 378 passed.

## Not tested

- An `Option` parameter left out has no new test; it is read as none, as before, and the existing tests that leave one out pass.
- The built server; an assistant's tool call over MCP, which reads its input through the same function but has no test of a parameter left out.
