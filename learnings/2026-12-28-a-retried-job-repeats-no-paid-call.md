# A job that runs again pays for nothing twice

A durable job that fails late and runs again no longer repeats the calls to a model it already made. Besides its prompts and tool calls, its journal now holds each:

- `text_small.embed(text)`, hosted or with an imported model folder;
- `narrator.speak(text)` and `painter.draw(prompt)`;
- `scribe.transcribe(audio)`, hosted or with an imported speech model;
- `ranker.rerank(query, items, text)`;
- call to an imported model file, `scorer(x)`;
- streamed connector call.

When the job runs again, each is answered from the journal as the provider answered it: an embedding's numbers to the bit, a picture's or a recording's bytes unchanged. No provider is asked a second time. A call that failed is made again, and so is a stream that failed or that the program stopped reading.

A job that began on an earlier release resumes: what its journal holds is served, and the rest is made once.

Not built yet: a request held for approval on `corvid serve` still makes these calls again on each approval.

The reference is [durability](../docs/book/10-agents.md#durability).
