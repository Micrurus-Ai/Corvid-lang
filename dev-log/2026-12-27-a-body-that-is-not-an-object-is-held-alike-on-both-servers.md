# A body that is not an object is held alike on both servers (toward readiness 667)

**What changed.** `a_refusal_says_one_sentence_on_both_servers` now sends five bodies that are not objects: `[]`, `[1]`, `"Bo"`, `3` and `null`. They go to four places: an action with several parameters, an action with one parameter, an action with one record, and a route's JSON body. The test requires the same status and the same JSON, every key alike, from both servers, and "Send an object." as the sentence.

**Why.** Tester 3 on the nightly of 2026-12-27 reported that a body of `[]` was refused by both servers, and that the built server's entry carried one more key, `"value":[]`.

**What was found.** It does not reproduce on main with these shapes. While exploring, I also sent arrays, strings, numbers and objects in place of a field and of a nested record. Every answer was the same on both servers. Readiness 667 stays open until the tester's program is in hand. I asked Desktop for it, and guessed at shapes not tried: a table-typed body, an approval and a streamed action.

**Tested.** `a_refusal_says_one_sentence_on_both_servers` 3 passed.

**Not tested.** The tester's own program, which the report does not include.
