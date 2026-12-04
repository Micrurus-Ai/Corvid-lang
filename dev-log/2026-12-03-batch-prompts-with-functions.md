# 2026-12-03: A `with batch` prompt can call functions

**What shipped (BR-6 in [batch requests](../docs/proposals/batch-requests.md); launch track item 13).**
- **Before:** a `with batch` prompt that called functions was `E0260`, because each function turn would be another batch. An overnight agent that needed tools paid the ordinary price.
- **Now:** each model turn is its own batch, labelled by its place in the prompt's conversation (`<conversation>/turn<n>`).
  - Each turn's custom id comes from that label, as any batch call's does, so each turn has its own id and none is submitted twice.
  - The job waits for each turn's answer, runs the functions it asks for, commits their results to the conversation journal, then sends the next turn.
  - A job that runs again serves every finished turn and function from the journal.
- **Provider check:** before anything is sent, `batch_adapter` checks that the provider answers with function calls.
- **OpenAI:** a batch answer is now read through the live call's own `completion_answer`. Before, the batch reader ignored a tool-call answer, so a function-calling turn would have failed. The tool-call-or-text decision now lives in one place for both paths.
- **Narrowed for now:** Anthropic is refused by name, because Corvid has no native function calling for Anthropic, live or batch. Filed at the front of the roadmap section; Message Batches accept tools and multi-turn messages, so the batch side follows the live one.
- **Tests:**
  - `a_batch_prompt_that_calls_functions_sends_each_turn_as_its_own_batch`: a durable job waits, then runs the function and sends the second turn, then answers; two batches, distinct custom ids, and the second turn carries the function's result;
  - `a_batch_prompt_that_calls_functions_needs_a_provider_that_answers_with_them`: refused by name, nothing submitted.
