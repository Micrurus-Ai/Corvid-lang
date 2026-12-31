# An answer from the prompt cache is in a held request's record

A request that waits for approval can use a `cacheable` prompt. The approval goes on from the answer the reviewer was shown, also when the server was restarted in between. The answer comes back as sure as the model was, so a step that asks a person below a confidence still asks.
