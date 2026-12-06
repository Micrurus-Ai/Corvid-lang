### A conversation's history in native code

**The gap.** A prompt that takes the conversation so far (`history: List<AiMessage>`) was refused by name in native code. It is how a chat assistant is written.

**A gap of my own, found here.** Reading the interpreter for this slice showed that the role messages slice merged the same day (NC-10a) left out a check: for any prompt with messages, the interpreter refuses a request longer than the answering model's declared context window. Native code sent it. It also sent messages in declaration order where the interpreter sends system messages first. Both are fixed here, by building one conversation the way the interpreter does.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-10b).
- **One conversation, in the runtime.** `corvid_runtime::conversation` holds the three segments (system messages, history, the turn), their role-labeled text, and `fit_to_window`: history is dropped oldest-first until the conversation fits the model's window less the tokens reserved for its answer, and a conversation that cannot fit with all history dropped is refused. The interpreter held this itself and now uses the runtime's.
- **The native call builds it.** The history is read from the argument's JSON the call already receives. A conversation with a history is recorded as its role-labeled text, as on the interpreter. For each model the call asks (a route's, a rollout's, a progressive stage's) it fits the conversation to that model's window; the compiler passes each declared model's window. An ensemble's members are sent the conversation whole, as on the interpreter.
- **A role no model accepts** in the history fails the call, naming the role and its position.

**Three tiers.** AI: a compiled chat service sends the same conversation, and forgets the same oldest messages, as the tested program. Backend: one rule for what fits, used by both tiers and tested on its own. UI: nothing new; a chat screen's history reaches the model the same way from either tier.

**Proof.**
- Unit: history is dropped oldest-first, the system messages and the turn never are, a conversation that cannot fit is refused, and a history argument is read from its JSON.
- Both tiers: three prompts with one history. A model with room is sent everything; a model with a 40-token window loses exactly the oldest history message on both tiers; a prompt with no role messages sends its text as the turn after the history. Both tiers send the same text and messages, and the binary releases every allocation.
