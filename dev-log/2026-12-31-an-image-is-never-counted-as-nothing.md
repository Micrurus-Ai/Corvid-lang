# An image is never counted as nothing

Three places counted an image, or what is sent beside it, for less than it is. All three were found by reading, in reviews of #1577 and #1523, and each is shown by a test.

- **The `@budget` bound of an `Option<PromptImage>`.** It was the seven bytes of `[image]` and no picture. Only a parameter that is a `PromptImage` itself sends a picture; one that may be left out is placed in the text as its record, the whole file in base64. The bound is unknown now, and says so.
- **The charge when a provider reports no count.** An image on a model of OpenAI or Anthropic whose family is not in the table was charged as nothing, though the estimate before the call counted the provider's largest ceiling. Both use one function now.
- **The warning that a ceiling is out of date.** It compared the provider's count with the prompt's text and its images. The functions a prompt offers, what they answered and the reply's schema are sent too, so a prompt with large functions could be told that a ceiling was wrong when it was not.

## What is left

An image that may be left out, or a list of images, is not sent as pictures. It is on the readiness list as 1197.

## Tested

On Linux: the 20 unit tests of the compile-time bound of model calls, the runtime's tests of images and of its model catalog, and `an_image_counts_in_the_compile_time_bound.rs`. Three of them are new, one for each place. On the code before this change each fails: the optional image has a known bound of $0.001096, the image on the unlisted model is charged as 23 tokens, its text alone, where 73,823 is the most it can be, and the warning is given for a request within what it sent.

## Not tested

A real provider's count. The rest of the suite, before the pull request's own full run.
