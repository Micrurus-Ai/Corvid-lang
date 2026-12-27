# A built program sends an image to a model

A prompt that takes a `PromptImage` now builds with `corvid build`:

```corvid skip
import "std:io" use PromptImage, io_read_image

type Caption:
    label: String

prompt describe(photo: PromptImage) -> Caption:
    with repair 1
    "Please describe {photo}."
```

The built program sends the request `corvid run` sends: the text "Please describe [image].", with the picture as an image part on the user's message. The picture's data never goes into the text.

When an answer does not fit `Caption` and the prompt has `with repair`, the retry sends the picture again, followed by a message that says what was wrong with the first answer. Before, `corvid run`'s retry dropped the picture, so the model was asked to try again about a picture it could no longer see.

Still refused by `corvid build`, by name, and run on the interpreter: an image prompt that streams its answer, or uses an ensemble, an adversarial check, progressive stages or functions.

A budget's estimate before a call counts a prompt's text only, so an image counts for nothing in it. The charge after the call uses the provider's own token count, which includes the image.
