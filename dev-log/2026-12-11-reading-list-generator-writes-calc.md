### The reading list's generator writes `calc`, and its check runs on every pull request

**Why.** The nightly of 2026-12-10 did not publish. On Windows x64, the step that builds and serves an app from the candidate archive stopped at `assert expand(author) in original` in `scripts/verify_reading_list.py`.

The reading list's suggestion agent in `examples/reading_list/src/main.cor` is generated from `suggest_title.cor.in` by `scripts/prototype_reading_list_ask.py`. The conversion of the repository to `calc` (#425) rewrote the generated region in `main.cor`: `fn suggestion_result` became `calc suggestion_result`. The generator still wrote `fn`. From then on, what the generator produces was no longer in the file.

**Why it took a day to find.** The only thing comparing the two ran in the release workflow, on one platform. No pull-request check ran the generator, so #425 merged green.

**What changed.**
- The generator writes `calc`.
- Pull-request CI runs `python3 scripts/prototype_reading_list_ask.py`, which exits non-zero when the file and the template disagree.

**Proof.** The script, run before the change, stops with "Generated suggestion agent differs"; after it, it exits 0. The workflow file parses.

**Not tested.** The Windows archive check itself was not re-run; it runs in the release workflow. The same nightly also failed on Windows Arm for an unrelated reason, a build error in the runtime, which is handled separately.

**Lesson.** A conversion that rewrites generated text must change the generator too. The scorecard records this as a regression from #425.
