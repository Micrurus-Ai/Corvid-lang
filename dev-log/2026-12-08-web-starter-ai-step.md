### The web starter shows its AI step, with no key (first run without an API key, F3b)

**Why.** `corvid new notes && corvid run` reaches an AI step in a minute with no account. `corvid new site --web && corvid serve` showed a page that said "Hello, Corvid!" and called no model, so someone who started in the browser never saw the thing Corvid is for. It was the last open piece of the launch track's first item.

**Why now.** The starter belonged to the frontend session, so on 2026-12-06 the change was asked in the frontend review file and not built. On 2026-12-08 the owner closed that session and gave its work to this one. The review file now carries the decision under each of its three items, and says who made it.

**What changed.** The web starter's route asks the `summarize` prompt and puts the answer on the page beside the greeting. A web project keeps its `answers/` folder and `[models] answers = "recorded"`; before, the scaffold removed both, because the starter called no model. The board starter still calls none and still keeps neither.

**The design, and what was left alone.**

- *The same prompt and the same question as the plain starter.* One recorded answer serves both, and someone moving between the two starters sees one program. A test serves the web starter and reads the summary, so a change to one starter's question that the other does not follow fails.
- *On the first route, not behind a form.* The first hour's point is to see an answer without doing anything. A form the visitor submits is a better second step and belongs in the book.
- *Still no assistant action.* A route calling a prompt is ordinary backend code. The page is still read with scripting off.

**Three tiers.** Frontend: the first page a newcomer serves shows typed model output rendered by `std/ui`. Backend: the route is three lines and the same recorded answers the interpreter and native code already serve. AI: the answer is decoded through `Summary` exactly as a live model's would be.

**Proof.** `the_web_starters_page_shows_its_ai_step_with_no_key` (create, serve, read the page and the banner), `a_starter_keeps_recorded_answers_only_when_it_asks_a_model`, and the first-run tests: 16 pass. Run by hand first: `corvid check`, `corvid test` and `corvid build --target web` on the new starter, and the served page.
