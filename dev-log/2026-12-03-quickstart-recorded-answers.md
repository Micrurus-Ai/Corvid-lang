# 2026-12-03: The quickstart starts from the starter as it is

**Found:** the book's quickstart (`docs/book/02-quickstart.md`) described an older `corvid new`. It said the starter greets you with the time, and its first model call required a provider key, which is the very step first run offline (B21) removed. A reader following it was told to configure an account before seeing the AI step, although the starter already answers it offline.

**Rewritten steps 1 to 3 (first run offline F3b, the quickstart half; launch track item 1), from a real `corvid new` run:**
1. **Run the starter:** it prints the greeting and a summary answered from `answers/summarize.jsonl`, with no account. The step explains `[models] answers = "recorded"`, the typed decode through `Summary`, and replaying the run.
2. **Change the question:** the run is refused, naming the prompt and how to record an answer, never a guess. You can add an answer by hand or record one.
3. **Connect a model:** `corvid run --live --record` keeps a model's answer, and `answers = "live"` asks the model on every run.

Steps 4 to 6 (files, the refused dangerous tool, `approve`) are unchanged. The docs drift gate passes.

**Remains in F3b:** the `--web` starter, which is the frontend roadmap's.
