### A compiled fan-out reports each item as it finishes (FP-5), and what the web first hour still lacks

**FP-5.** Native fan-out (NP-4) runs through the group runner a `parallel:` block uses, which already reports to a watched run's `RunProgress`. Nothing proved it for a fan-out. `a_native_fan_out_reports_its_items_as_they_finish` runs three compiled-style items under `at most 2` with the first held open: a watcher on another thread sees the group labelled `parallel for lead`, as the interpreter labels it, with two of three finished and one running, before the join closes it with three.

**Found: nothing outside a compiled binary can watch it.** The receipt, the status read and the progress stream are in `corvid serve`, which runs actions on the interpreter. A compiled server serves none of them. Filed in the fan-out proposal, beside compiled served streams, which wait on the same frontend review.

**The first-run item, read again.** The roadmap listed the quickstart chapter as still to do. It already runs on the starter's recorded answers, and `corvid serve` answers from them too (`serve_recorded_answers`). What is left is the `--web` starter, whose page calls no model, so the web first hour never reaches the AI step. The starter is frontend's ("the app declares no assistant actions"), so the change is asked as item 3 of the [frontend review file](../docs/proposals/frontend-review-2026-12-06.md) rather than built.

**Three tiers.** Frontend: the progress a page shows for an interpreted run is the same shape a compiled one reports, once a compiled server serves it. Backend and AI: nothing new runs; one claim that was only assumed is now tested.
