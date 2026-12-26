# One conversation loop for function-calling prompts

When a prompt lets the model call a program's functions, the rules of that conversation now live in one place in the runtime. Those rules are:

- the eight-call limit;
- one id per call;
- a whole turn read before any of it runs;
- the durable job's journal;
- the words of each refusal.

Nothing a program does changes. This is the first step towards built programs running these prompts. Native code will call the same loop instead of keeping a copy of its rules.
