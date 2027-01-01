# A server says that its recorded answers are missing

An AI tester of the fourth round copied a built server without its `answers/` folder. It started as normal and said "model calls answered from recorded answers", naming a folder that was not there (readiness 1245).

**Decided.** The same line says that there is no such folder and what to copy. **Considered:** refusing to start. A question with no recorded answer already fails by name, a page that asks no model works without the folder, and a program that started yesterday would not start today. The line is made in one place for `corvid serve` and a built server.

**Tested.** On Linux: the line with the folder and without it, and a built server started both ways. **Not tested:** the full suite, which CI runs.
