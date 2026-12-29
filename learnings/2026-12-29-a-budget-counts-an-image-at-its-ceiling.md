# A budget counts an image at its model's ceiling

An agent with `@budget` that sends a picture (`PromptImage`) is now checked when it compiles. Each image counts at the most tokens one image can take on the model the prompt calls, at that model's input price. For example, 1,568 on a Claude model before 4.7, or 1,445 on `gpt-4o`. A budget below that worst case does not compile, and the error gives the bound.

The model needs `provider: anthropic` or `provider: openai` and a `name:` that provider lists. With any other model, the image's worst case is unknown. The budget is then held as the program runs, against what each call actually costs, as before.

An application contract publishes the same bound for such a prompt, where before it said the cost was unknown.
