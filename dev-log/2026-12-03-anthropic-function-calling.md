# 2026-12-03: A prompt that calls functions runs on Anthropic models

**What shipped (AI breadth; filed by batch requests BR-6, the same day).**
- **Before:** Anthropic's adapter used Anthropic's `tool_use` only to force structured output. A prompt that took functions could not run on an Anthropic model at all, live or batched.
- **Now:** `llm/anthropic_tools.rs` translates the one tool-turn shape the interpreter speaks (chat-completions definitions, an assistant `tool_calls` message, `tool` results) to Anthropic's and back:
  - each definition becomes an Anthropic tool, `{name, description, input_schema}`;
  - an assistant turn becomes `text` and `tool_use` blocks;
  - consecutive results become one user message of `tool_result` blocks, since Anthropic's roles alternate;
  - a `tool_use` answer is read back into the shared `tool_calls` shape, each call's input as JSON text;
  - the final turn sends `tool_choice: none`.
- **Batches:** the live call and Message Batches build their request and read their answer through the same functions, so a `with batch` prompt that calls functions (BR-6) now runs on Anthropic too.
- **Tests:**
  - unit tests for the translation in both directions, including a round trip: an answer read back into history is what Anthropic sent;
  - `an_anthropic_model_calls_the_prompts_function_and_answers_from_its_result`: a fake Anthropic server asks for `lookup("7")` and then answers with text. The second request carries the `tool_use` block and its `tool_result`.
