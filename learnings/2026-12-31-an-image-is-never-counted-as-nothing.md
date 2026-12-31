# An image is never counted as nothing

A prompt sends a picture only for a parameter that is a `PromptImage` itself. An `Option<PromptImage>` or a `List<PromptImage>` is placed in the text as its record, the file's content in it, and an agent that reaches such a prompt has no cost bound, so `@budget` says why. Write one prompt that takes the picture and one that does not, and choose between them in the agent. See [prompts](../docs/book/11-prompts.md).
