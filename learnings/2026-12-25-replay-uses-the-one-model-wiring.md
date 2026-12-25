# A replay asks the models `corvid run` asks

`corvid replay`, `corvid jobs replay`, `corvid test --from-traces` and `corvid trace-diff` now answer model calls the way `corvid run` does. A replay reaches every provider whose key is set (Anthropic, OpenAI, Gemini, an OpenAI-compatible endpoint, a local Ollama), and a project that says `answers = "recorded"` in `corvid.toml` answers from its `answers/` folder in a replay too.

Before, these commands knew only `ANTHROPIC_API_KEY` and `OPENAI_API_KEY`, so a differential replay of a run that used another provider, or recorded answers, stopped with "no LLM adapter registered for model".

In a recorded project, a differential replay against a named model gets the recorded answer, as a run would. To replay against a live model there, start the replay with `CORVID_ANSWERS=live`.

A built program's replay already asked the same models; nothing changes there.
