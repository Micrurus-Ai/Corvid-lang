# An image is never counted as nothing

## Fixed

- **`@budget` no longer gives a bound for a prompt that takes an `Option<PromptImage>`.** The image was counted as seven characters. It is placed in the text as the whole file, so its cost has no bound, and the report says so. A `@budget` that could be checked at compile time is then held when the program runs.
- **An image is charged when the provider reports no token count,** also on an OpenAI or Anthropic model whose family Corvid does not list. It was charged as nothing.
- **The warning that an image ceiling is out of date** no longer appears because of the functions a prompt offers or the shape of its reply.
