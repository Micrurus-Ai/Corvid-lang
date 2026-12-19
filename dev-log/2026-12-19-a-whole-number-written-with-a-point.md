# A whole number written with a point is not called out of range

Part of readiness item 234: `"portions": 8.0` was refused as "the out-of-range integer 8.0".

## What was wrong

The decoder refuses `8.0` for an `Int`, as it should: an `Int` is written without a point, and nothing is rounded on the way in. But it put every number with no fraction that was not an integer token into one branch, the one for numbers too large to hold, so 8.0 was called out of range. The reader looks for a range and there is none.

## What changed

A number with a point, no fraction, and small enough that a float names exactly one whole number (below 2^53) is found as "8.0, a whole number written with a decimal point". Larger ones are still out of range, and `1.5` is still "the fractional number 1.5". Both servers decode through this one function, so both say it.

## Considered

Accepting `8.0` as 8. Nothing would be lost, and `Float` already accepts `2`. Kept refusing: a client that sends floats for whole numbers will send `8.5` one day, and the refusal that arrives then is better met on the first request than in production. The message now says what to change.

## Tested

- `a_whole_number_written_with_a_point_is_not_called_out_of_range` (corvid-vm): 8.0, -3.0, and 1e30 still out of range.
- Library tests of corvid-public-json and corvid-vm: 377 passed.

## Not tested

- The new test was written with the change and not run against the old code; the old wording is the one the tester reported and the removed branch produced.
- The built server, by running one; it calls the same decoder.
