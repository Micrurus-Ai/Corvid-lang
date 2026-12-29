# An unchecked budget says why

When the compiler cannot work out the worst case of an agent with `@budget`, it now says so, with warning `W0252` on the `@budget` line, and names each reason. For example: a prompt with no `max_tokens`, text with no longest length, a conversation history, an image on a model with no published ceiling, a tool's result sent back to the model, or the deployment's default model.

The program still compiles and the budget is still held as it runs, against what each call actually costs. To have it checked while compiling, give each named reason a bound. `corvid check`, `run`, `serve`, `build` and the editor all show the warning.
