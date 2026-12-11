### `corvid upgrade check` lists what will stop compiling

**Why.** The owner decided on 2026-12-11 to solve what hurts developers when a language moves under them (market readiness, item 85). Other languages make you upgrade and read the errors. Proposal: [upgrades without pain](../docs/proposals/upgrades-without-pain.md), slice 1.

**What was there.** Two commands each held half of "what must change before the next release". `corvid upgrade check` reported a fixed list of text substitutions and did not compile the project. `corvid fmt` rewrote `fn` to `calc` and the `fn (x) ->` lambda. A project full of `fn` got a clean report from `upgrade check`.

**What changed.**
- The warnings for something that will stop compiling are named in one list, `corvid_types::STOPS_COMPILING` (`W0211`, `W0212`), with `stops_compiling()` on a warning.
- `corvid upgrade check` compiles each source file and reports each such warning by file and line, saying whether `upgrade apply` rewrites it.
- `corvid upgrade apply` makes the rewrite `corvid fmt` makes, through one function both call.
- A file with errors is reported as not checked and fails the check.
- The warnings' hints and five code comments said "compiles for one release". The stability page now gives two releases and six months; they say that, and the generated error reference is regenerated.

**Decisions.**
- *The existing command, not a new one.* `check` already promised to report migrations without changing files.
- *The compiler's warnings, not a second detector.* The preview is complete because the stability rule makes every future refusal a warning today; reading the warnings is reading that rule.
- *A retired call (`W0210`) is not listed.* It is the program's own interface marked `@retired`, not something a Corvid release refuses.
- *An uncompilable file fails the check.* Passing over it would report a project as ready when it was not looked at. An older test fed `upgrade check` a legacy file that does not compile and counted two findings; it now expects the third.

**Three tiers.** One list covers routes, views and prompts because they are one program. An assistant reads `--json` and can run `apply`. The interface gains nothing here.

**Tested.** `upgrade_preview`: the declaration and the lambda are listed by line and code; JSON carries line and code; `apply` rewrites both and the check then passes and the program still compiles with no deprecation left; a clean project passes; a file with errors is reported; the marked warnings are the two this release has. Run with the existing upgrade, reference-app, claim, fmt and deprecation tests: 44 of 44. The error reference's drift test passes after regenerating.

**Not tested.** A project of many files with imports between them (each file is compiled at its own path; I ran one-file projects). Windows. The whole CLI test set; CI runs it.

**Found and left.** The report's text format is the old one (`occurrences=1 replacement=...`), which reads poorly for a per-line finding; rewording it changes output other tests read, so it is left for its own change. Filed with item 85's remaining work in the proposal.
