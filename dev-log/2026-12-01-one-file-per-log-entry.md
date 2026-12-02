### One file per log entry

Every pull request added its entry at the top of `dev-log.md` and `learnings.md`, so each merge put every other open pull request into conflict. On 2026-12-01 alone that cost three rebases and full CI reruns, with three sessions working at once. The owner agreed to give each entry its own file, in `dev-log/` and `learnings/`, named `YYYY-MM-DD-short-name.md` so the folders list in date order. Separate files never conflict.

The two old files stay unchanged as the archive before 2026-12-01: editing their tops would itself conflict with every pull request in flight. AGENTS.md (a new rule, "One file per log entry"), CONTRIBUTING.md and the parallel-sessions guide now point to the folders.
