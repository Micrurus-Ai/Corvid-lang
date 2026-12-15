### What works today names the models

**Why.** A developer's first question about an AI feature is "does it work with my provider?". The page that says what works did not say. The owner asked for the board to be tried with a large and a small model of each provider on 2026-12-15, and the results belong where a reader looks before choosing.

**What this change does.**
- A row for model providers: Claude, OpenAI, Gemini, a local model, and any server that speaks OpenAI's API, with the two tests behind this week's fixes (an answer written in parts, and a typed answer's kind written before its contents).
- Under the starter board, a table of the nine models the board's assistant was checked with and how many of ten messages each got right.

**Decisions.**
- The results table says how it was measured: one run per model, started by hand, a paid call. It is a record of a check on a date, not a promise held by a test, and the page says so. A difference of one message is called what it is, noise.
- Gemini is named as a provider Corvid calls and as not tried on the board. No key was available.

**Tested.** The launch check's gate for this page: the new row's two tests exist.

**Not tested.** The numbers are not re-run by any test; they are the runs of 2026-12-15.
