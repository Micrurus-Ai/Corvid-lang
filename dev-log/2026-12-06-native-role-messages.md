### Role messages in native code

**The gap.** A prompt written as `system:` and `user:` messages was refused by name in native code, together with a prompt that takes a history parameter, under one message. Most production prompts have a system message.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-10a).
- **The compiled code renders each message.** The code that fills the prompt's template with its arguments' JSON texts now renders each role message the same way, and hands the texts and their roles to the native prompt call.
- **The call sends them as role messages** with the first request to each model, an ensemble's members included. A repair's retry is its retry text alone, as on the interpreter.
- **A provider cache after system messages.** `with provider_cache` on such a prompt marks the end of its system text. The provider cache slice had to refuse that case; it no longer does.

**Narrowed, and said so.** A history parameter is still refused, now by its own name. It is NC-10b: the rule that drops the oldest history to fit a model's context window lives in the interpreter and moves to the runtime first.

**Test tool.** The stand-in model's request log now writes each request's role messages.

**Three tiers.** AI: a compiled service sends the same system and user messages, and caches the same system text, as the tested program. Backend: one rendering path for templates and messages. UI: nothing new.

**Proof.** Two role-message prompts, one with a provider cache and one with three messages, run on both tiers. Both send the same text, the same role messages in order and the same cache point (after the system text for the first, none for the second), and the binary releases every allocation.
