### The default model's context window applies

**Why.** A model declares its context window (`context_window: 8000`), and a prompt with a history drops its oldest messages to fit. That worked for a prompt that names its model. A prompt that names none is answered by the default model, and the window was looked up by the call's own model name, which is empty then: no window applied, on either tier, and a long history was sent whole to a model that could not hold it. Found building native streamed prompts, filed, and fixed here.

**What changed.** The runtime answers one question, "which model answers a call sent to this name" (`Runtime::answering_model`: the name, or the default model when there is none). The interpreter's whole-answer and streamed paths and the native call and stream all look the window up by that answer.

**Decision.** The alternative was to resolve the default model earlier and pass its name everywhere a model name travels. That changes what is recorded for a call (an empty model is recorded as the default today in some places and not others) and reaches far beyond windows. One lookup helper fixes the reported weakness with no change to any record.

**Three tiers.** AI: a chat prompt answered by the default model no longer overflows its window. Backend: one rule on both tiers. Frontend: nothing new.

**Proof.** A both-tier test: with the default model set to one that declares a 40-token window, a prompt that names no model drops its oldest history message, and both tiers send the same conversation.
