### "No model is named" says how to run from recorded answers

**Why.** Found by running the outsider brief a second time, from scratch, on main. The program was one file, as the README's first example is, so it had no `corvid.toml`. `corvid test` stopped on a prompt with no recorded answer and gave the line to paste into `answers/triage.jsonl`. With it pasted, the test passed. Then `corvid serve` answered the first ticket with a 500, and its log said only "no model is named ... set CORVID_MODEL". A test answers from recorded answers by itself; a run does so only when the program says so, and nothing mentioned that.

**What changed.** The refusal now ends: "To run with no model at all, answer from the recorded answers in `answers/`: set CORVID_ANSWERS=recorded, or `answers = "recorded"` under `[models]` in corvid.toml."

**Decision.** Where answers come from stays a choice the program or the person states. A run that found an `answers/` directory and used it unasked would be a hidden default about what the program's AI does. The message names the choice instead.

**Proof.** `a_program_with_no_model_is_told_how_to_use_its_recorded_answers`: a one-file program with a recorded answer and no `corvid.toml` is refused with both ways named, and runs with `CORVID_ANSWERS=recorded` and no key. The other first-run tests pass, on the interpreter and natively.

**Not tested here.** The new test was not run against the old message. `corvid serve` is not in the test; it gives the same refusal, as its log showed.
