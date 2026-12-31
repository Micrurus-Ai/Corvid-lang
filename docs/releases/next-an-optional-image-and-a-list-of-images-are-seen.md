# An image that may be left out, and a list of images, are sent as pictures

This page is the record the next release's notes copy: under "What changed meaning". It is not a release's notes by itself.

A prompt that takes an `Option<PromptImage>` or a `List<PromptImage>` now sends its pictures to the model, on `corvid run`, `corvid serve` and in a built program. Before, each file was written into the prompt's text in base64: the model saw no picture, and its tokens were paid for.

**What to do.**

- Use a model that accepts images. One that does not, such as a local text model, may now refuse such a prompt.
- Expect other answers, and a smaller bill. A recording made by an earlier release still replays. Recorded answers (`CORVID_ANSWERS`) do not hold images yet, so such a prompt is now refused there by name, as one with a plain `PromptImage` always was: answer it live.
- In a `@budget`, an image that may be left out counts as one image. A list counts the most its `where len_between(...)` allows. A list with no such rule still has no worst case, and the report says what to write.

An image inside a record of your own is still written into the text. Pass it as a parameter of its own.
