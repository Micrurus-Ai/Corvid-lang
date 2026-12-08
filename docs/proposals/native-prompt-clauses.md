# The remaining prompt clauses in native code

**Status:** planned 2026-12-05; NC-1 to NC-9 built 2026-12-05 and NC-10, conversations, 2026-12-06; the two stream clauses remain, waiting on native streamed prompts. No grammar change: every clause here is already parsed, checked and run by the interpreter. This makes native code run each one the same way instead of refusing it.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** "Native prompts honour only part of a prompt's clauses" in [backend-ai-roadmap](../backend-ai-roadmap.md). It follows [guarded prompt routes](native-prompt-routes.md), which did the routes.

## The problem

```corvid
prompt classify(ticket: String) -> String:
    cacheable: true
    """Classify {ticket}."""
```

A program built with `corvid build` refuses any prompt that uses one of these clauses, by name, and the program runs on the interpreter only: a conversation (`system:`/`user:` messages or a history parameter), `min_confidence`, `cacheable`, `with provider_cache`, a judge's guard, `escalate_to`, `calibrated`, a required capability or output format, `progressive`, `rollout`, `ensemble` and `adversarial`. These are the clauses a production AI application uses to control cost and quality, so today the fastest tier is closed to the programs that most need it.

## The rule for every slice

1. **The runtime does the work, once.** A native prompt call goes through one export, `corvid_prompt_call_typed`, which already shares model selection, the model call, tracing, replay, batching and the repair text with the interpreter through `corvid-runtime`. A clause is added by giving that export the clause's compile-time facts and having it call the runtime function the interpreter calls. Where the clause's logic lives in the interpreter crate today, it is moved to `corvid-runtime` and both tiers call it; it is never copied.
2. **Both tiers make the same calls.** Each slice ships a test that runs one program on the interpreter and as a native binary and compares the recorded trace: the same model calls, in the same order, with the same events for the clause. A recording made on one tier replays on the other.
3. **Refused by name until then.** A clause not yet built stays in `prompt_support::native_prompt_refusal`, the one list the native-ability scan and the lowering both ask.

## Where each clause lives today

Surveyed 2026-12-05.

| Clause | Interpreter | Already in the runtime | What the native call lacks |
|---|---|---|---|
| `cacheable` | passes a flag to `call_llm_cacheable` | the whole prompt-response cache | the flag |
| `with provider_cache` | computes the cache point from the template | the cache write price check, the adapters | the cache point |
| `rollout` | chooses the variant, records it, selects | the choice (replay-aware) and the selection | both models and the percent; the record |
| judge's guard | one more model call after each decode, inside the repair loop | nothing; the scoring touches only the runtime | criteria and floor; the scoring moved |
| `calibrated` | records confidence against correctness | the store | the call's confidence |
| required capability or format | picks the cheapest model that qualifies | the selection | the requirement; sampling resolved at run time |
| `progressive` | a loop of calls with confidence thresholds | selection | stage models and thresholds; a confidence per reply |
| `adversarial` | three calls to other prompts | the contradiction test | an expansion into three native calls |
| `ensemble` | parallel calls and a vote | the vote | members, weights, escalation; values that carry confidence |
| conversation | builds role messages, trims history to the context window | the request's `messages` | the messages, the history, the window |
| `min_confidence`, `escalate_to` | checked on a streamed answer | nothing | native code has no streamed prompts yet |

## Slices, cheapest first

- [x] **NC-1. `cacheable`** (2026-12-05). The export takes the flag and the first attempt goes through the runtime's prompt-response cache. A repair retry is never answered from the cache nor kept in it, as on the interpreter. Test: `a_cacheable_prompt_is_answered_from_the_cache_on_both_tiers`.
- [x] **NC-2. `with provider_cache`** (2026-12-05, for a template prompt). The cache point is a fact of the declaration, so the rule that computes it moved from the interpreter to `IrPrompt::provider_cache_point`, which the lowering reads too, and the export passes it in every attempt's request. What a built binary sends is now visible to a test: the stand-in model writes each request to the file `CORVID_TEST_MOCK_LLM_REQUESTS` names. Test: `a_provider_cache_marks_the_same_point_on_both_tiers`. A cached prompt with `system:` messages marks the end of its system text; it is a conversation, so it waits for NC-10.
- [x] **NC-3. `rollout`** (2026-12-05, ahead of NC-2, which waits on a way to observe a binary's request). Built more simply than planned: the prompt export is unchanged but for one value. A second small export, `corvid_prompt_rollout_variant`, asks the runtime for the choice; the runtime's `choose_rollout_recorded` makes it and writes `AbVariantChosen`, and the interpreter calls that too instead of writing the record itself. The lowering uses the answer to pick the model's name and that model's sampling, and tells the prompt export the model was chosen by name with no route arm, so the selection is recorded as on the interpreter. Test: `a_rollout_makes_the_same_choices_on_both_tiers`.
- [x] **NC-4. A judge's guard** (2026-12-05). `judge_score` and the guard's two messages moved to `corvid-runtime` (`judged_guard`), and the interpreter calls them there. The export takes the criteria and the floor; after each decoded answer it shows the judge what the interpreter shows it (a text answer as its text, any other as its public JSON, read back from the decoded value so an undeclared key the model sent is not shown). A score below the floor releases the answer and is an unusable reply the repairs retry with the verdict; a judge that cannot be asked stops the call. Test: `a_judges_guard_asks_the_same_questions_on_both_tiers`.
- [x] **NC-5. `calibrated`** (2026-12-05, with NC-9). The export records each decoded answer's confidence against the correctness its model reported, through the runtime's store, as the interpreter does. It is proven through a weighted ensemble, the one reader of that store.
- [x] **NC-6. A required capability or output format** (2026-12-05, ahead of NC-5). `Runtime::select_cheapest_model_recorded` selects the cheapest declared model that qualifies and writes `ModelSelected`; the interpreter calls it instead of writing the record itself. A small export, `corvid_prompt_select_by_requirements`, answers the model's name to a native binary. Sampling for a model known only at run time is chosen in generated code by comparing that name with each declared model's, since each one's sampling is known at compile time. The prompt's `output_format:` is also passed to the prompt export, so a model a route arm or a rollout chose is held to it as on the interpreter. Test: `a_required_capability_selects_the_same_model_on_both_tiers`.
- [x] **NC-7. `progressive`** (2026-12-05, for a prompt whose arguments hold no grounded value). The export's attempt loop became a loop over stages: the compiler writes the stage list as JSON with each model's resolved sampling, and for each stage the export records the selection, asks with the prompt's repairs, and keeps the answer when its confidence (the model's own, never above the prompt's declared confidence) reaches the stage's threshold; otherwise it releases the answer and asks the next stage. The two records (`ProgressiveEscalation`, `ProgressiveExhausted`) moved into the runtime, which the interpreter calls. Test: `progressive_stages_escalate_alike_on_both_tiers`.
  - [x] Widen: a progressive prompt with a grounded argument (2026-12-08). The lowering reads each grounded argument's confidence from its attestation (`corvid_grounded_value_confidence`) and passes the least, with the declared confidence, as the cap the stages compare against, as the interpreter's `composed_confidence` caps it. Found and fixed on the way: native code attested every grounded prompt answer with the prompt's declared confidence, where the interpreter attests it with the answer's own (the model's, capped by the declaration and the grounded arguments); a grounded answer now asks the call for its confidence (`answer_facts`) and is attested with it. Test: `progressive_stages_count_a_grounded_arguments_confidence_alike`.
- [x] **NC-8. `adversarial`** (2026-12-05). Built without a lifted agent. The expansion that already rewrites a guarded prompt call rewrites a call to an `adversarial:` prompt in place: two `let`s call the proposer with the call's arguments and the challenger with the proposal, and the call itself becomes the adjudicator's, with the proposal and the challenge. The three are ordinary prompt calls, so a failure unwinds like any and the ownership pass treats them like any. The recording step needed no new IR form: the adjudicator's call carries the name of the prompt it adjudicates for (`IrCallKind::Prompt`'s `adversarial_of`), and the export, which already holds the call's two arguments and its decoded answer, hands them to `Runtime::record_adversarial_verdict`, which the interpreter now calls too. A stage prompt that uses a refused clause, or is itself adversarial, refuses the build by name. Test: `an_adversarial_pipeline_runs_alike_on_both_tiers`.
- [x] **NC-9. `ensemble`** (2026-12-05, for an answer that is text, a whole number or a boolean). The compiler writes the members, whether the vote is weighted and the escalation model as JSON, each with its resolved sampling. The export records each member's selection in order, asks all members at once, decodes each answer, votes, and sends a disagreement to the escalation model; every answer but the winner is released. The vote (`Runtime::ensemble_vote`, weighted by recorded accuracy) and its record (`record_ensemble_vote`) moved into the runtime, which the interpreter calls. Test: `an_ensemble_votes_alike_on_both_tiers`.
  - [x] Widened 2026-12-06: an ensemble whose answer is a record, a list or another type. Both tiers now vote on each answer's public JSON text (a text answer as itself); the interpreter wrote a non-text answer in its own value form before. Two members that give the same record agree however the model ordered its keys or whatever extra keys it sent. Test: `an_ensemble_votes_on_a_record_alike_on_both_tiers`.
- [x] **NC-10. Conversations,** in two slices.
  - [x] **NC-10a. Role messages** (2026-12-06). A prompt written as `system:`, `user:` and `assistant:` messages has each rendered by the compiled code, as its template is, and handed to the export with the roles; the export sends them with the first request to each model (an ensemble's members included). A repair's retry is its retry text alone, as on the interpreter. `with provider_cache` on such a prompt marks the end of its system text, which closes NC-2's narrowing. Test: `role_messages_are_sent_alike_on_both_tiers`.
  - [x] **NC-10b. A history parameter** (2026-12-06). `MessageSegments` and the rule that drops the oldest history to fit a model's context window moved to `corvid_runtime::conversation`; the interpreter uses them there. The export builds the history from the argument's JSON it already receives, records a conversation with a history as its role-labeled text, and for each model it asks fits the conversation to that model's declared window, which the compiler passes for every declared model. A history entry with a role no model accepts fails the call. Test: `a_conversation_with_history_is_sent_alike_on_both_tiers`.
  - Fixed with it: NC-10a sent role messages without the window check, so a role-message prompt too long for its model's declared window was sent natively and refused on the interpreter; and it sent messages in declaration order where the interpreter sends system messages first. Both now come from the one conversation.
- [ ] **NC-11. `min_confidence` and `escalate_to`,** after native streamed prompts exist.

## Alternatives considered

- **Lower each clause in the code generator.** The generator would hold a second copy of each clause's logic in generated code, the kind of copy that drifts. Refused: the runtime already holds the first copy.
- **Run a refused prompt through an embedded interpreter inside the native binary.** It would make every clause "native" at once, and none of them faster, and a binary would carry two execution engines with separate ownership rules. Refused.
- **Leave them on the interpreter.** Honest, and what happens today, but "narrowing is temporary".

## Across the tiers

- **AI:** the clauses are how an author controls what an answer costs and how far it is trusted. Running them natively means a compiled service makes the same model calls, at the same price, as the program the author tested.
- **Backend:** one trace format and one replay for both tiers: a run recorded in production replays under `corvid run`.
- **Frontend:** nothing changes in what a screen calls.

## Not in scope

- New clauses, or any change to what a clause means.
- Streamed prompts in native code.
