# Native code says when a fallback answered a question nobody recorded (readiness 661)

**What was wrong.** A prompt inside `try ... else` meets a question with no recorded answer. On the interpreter, `corvid run --target interp` and `corvid serve` write "answered by a `try ... else` fallback", with the question and the line to paste. `corvid run` when it picks native code, a built program and a built server's log wrote nothing. Testers 1, 4 and 5 found it. On a built server, an item was stored with the fallback's answer and nobody was told why or what to add.

**The fix.**
- The notice's wording is one function, `corvid_runtime::llm::recorded::fallback_notice`, beside the code that writes the missing answer's message. The interpreter calls it where it said the notice itself.
- Native code's held outage now carries the notice that a fallback taking it should say (the `said_by_fallback` field of `Caught`, which travels with the outage through a parallel group's join). Only a missing answer sets it today. Another failure a fallback should name, such as a recorded answer that is not one of the prompt's choices (readiness 687, which Desktop is taking on the interpreter), sets its own sentence there.
- The IR's `Clear` step says whether a `try`'s `else` is taking the outage (`Clear { by_fallback }`). Then native code calls `corvid_outage_taken_by_fallback`, which forgets the outage and writes the notice.
- Before a retry, or when an `Err` stands, it calls `corvid_outage_clear` as before, which writes nothing. The interpreter also writes nothing then, so a question retried twice and then answered by the fallback is told once.

**How the alternatives compared.**
- Writing the notice where the prompt fails would tell of questions that a retry then answered, or that no `try` catches (those already stop the program with the same message).
- A new IR step beside `Clear` would add a second "forget the outage" for each pass to learn. A field on the one step keeps every pass's match as it was.

**Tested.**
- `a_fallback_says_so_on_both_engines` (2 passed). One program runs with `corvid run --target interp` and `--target native`, and the answer and every notice are compared whole. A retried question is told once, and the answered one not at all. One route runs under `corvid serve` and on a built server, and the answer and each log's notice are compared.
  - The test fails with the native notice silenced: native code printed no notice on either side.
- `unrecorded_answer_falls_back` and `run_entry_boundary`. The library tests of corvid-ir, corvid-codegen-cl, corvid-runtime and corvid-vm. `outage_expansion`, `replay_native`, `native_try_else`, `failure_in_contract`, `native_prompt_json` and `native_prompt_streams`. `cargo check --workspace --all-targets`. (Counts are in the pull request.)

**Not tested.** A fallback inside a parallel arm's `try`. It takes the same runtime call, but no test runs one.

**What a built server's notice says.** A built server names the copy of `answers/` that its build put in `target/bin`, which is the file it reads, where `corvid serve` names the project's own. The test compares the two notices from `answers/` on. Readiness 673 is about saying where a built server reads its answers.
