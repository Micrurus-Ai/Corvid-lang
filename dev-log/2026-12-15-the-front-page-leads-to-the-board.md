### The front page leads to the board

**Why.** The owner asked for the README to be read as a first-time visitor would and for what was weak to be fixed. Eleven things were found and the owner said to fix all of them (2026-12-15). They were about order and length; nothing on the page was untrue.

**What changed, by finding.**
1. *The visitor could not get what they had just watched.* "Try it in one minute" now ends with `corvid new board`, `cd board`, `corvid serve --dev-sign-in` and the address to open. `corvid new hello` follows as the smallest program; its line is unchanged, because a test holds the installers, the book and `corvid doctor` to it.
2. *Install was far down.* It is now directly under the board excerpt, ahead of the service example.
3. *The headline says "Interface" and no code showed one.* The excerpt gains the board's `move_button`, two lines in which a button is made from the action.
4. *The comparison was opinion.* A sentence above the table gives the measured count, 396 lines of TypeScript in seven files against the whole board in 250 lines of Corvid, with a link to both. The launch check's excerpt gate now holds those numbers to the counting script as well. Two cells of the table that were jibes ("Logs and guesswork", "Found on the bill") say what happens instead.
5. *"Why developers choose Corvid" was nine paragraphs and claimed users.* It is "What you get", six paragraphs. Every sentence kept is one that already had a test behind it; three sentences left the page and their rows left the claim inventory.
6. *Which models work* is said in one line under the install.
7. *"Run the example above"* is directly under the example.
8. *Internal words.* "Market readiness, item 25" is gone from the install section, and the documentation list is the pages a visitor needs, with the roadmap, architecture, contributing and build journal on one line for people working on Corvid itself.
9. *No way to reach us.* Questions and bugs go to GitHub Issues. The owner was asked where they should go and had not answered; Issues exists already and is the least surprising place. It is one line to change.
10. *"Production-shaped service"* is "a working service".
11. *The playground line* is in the install section, as the way to try Corvid with nothing installed.

**Decisions.**
- The install block is fenced `sh`, not `console`. The test that runs the README's example reads the first `console` block as the requests it sends; with the install block moved above the example, a `console` fence there would have been read as the requests.
- The service example keeps its own heading, "A whole service in 28 lines", so a reader scanning headings finds a program they can paste.
- The model line names providers Corvid calls directly and "any server that speaks OpenAI's API". It does not name Mistral: its small model was tried today only outside Corvid, and its large model needs a fix that is not merged.

**Tested.** The launch check's tests (35, one new for the TypeScript count) and all four pull-request gates on the real page: 24 claims with tests, the excerpt's 20 lines in the starter in order, 250 and 396 as counted.

**Not tested locally.** The three Rust tests that read the README (`readme_example_runs`, `the_first_project_has_one_name`, `book_snippets_compile`); the page was written to what each reads, and CI runs them. How the page looks on GitHub.
