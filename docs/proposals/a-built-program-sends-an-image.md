# A built program sends an image to a model

**Status:** building. Closes readiness item 390.

## What is wrong

A prompt that takes a `PromptImage` sends the picture to the model as an image part beside the text, and writes `[image]` where the picture appears in its words. `corvid run` does this. `corvid build` refuses such a prompt by name ("declares an image parameter (`PromptImage`)"). Native code would otherwise have written the image's JSON into the prompt's text, so the model would never have seen the picture. A built program therefore cannot ask a vision model about a picture.

## The design, in a realistic program

```corvid
import "std:io" use PromptImage, io_read_image

type Caption:
    label: String

prompt describe(photo: PromptImage) -> Caption:
    "Please describe {photo}."

agent main() -> String:
    return match io_read_image("photo.png"):
        Ok(photo) -> describe(photo).label
        Err(message) -> message
```

`corvid build` builds it, and the built program sends the request `corvid run` sends: the text "Please describe [image].", with the picture as an image part on the user's message.

## How

- **One function for both engines.** The interpreter's two steps move into the runtime: reading an image argument, with its checks ("invalid image for photo: …"), and attaching the images to the last user message of the conversation, or to a new one. The interpreter and native code both call it. A built program does not carry the interpreter, so the logic must live where both can reach it.
- **Native code writes `[image]`** for an image parameter's place in the text, as the interpreter's template rendering does. It still records the image's whole value as the call's argument, as the interpreter's trace does, so a recording replays on either engine.
- **The compiler names the image arguments.** It passes their positions to the runtime with the call, so the runtime never guesses from a value's shape. A record that happens to have a `media_type` and a `data_base64` field is not an image.

## Alternatives considered

- **Detect an image by its JSON shape in the runtime.** Rejected: a user's own record with the same two fields would be sent as a picture.
- **Keep two copies of the attaching rule, one per engine.** Rejected by the single-source rule. These are exactly the two places that would drift.

## The three tiers

- **Backend:** a built program, server or job can ask a vision model about an uploaded or read file, as `corvid run` and `corvid serve` can.
- **Interface:** a page that uploads a photo gets the same caption from a built server as from `corvid serve`.
- **AI:** an assistant calling a declared action that looks at a picture gets the same answer on both servers.

## Interpreter and native code

One test runs the program on the interpreter and as a built binary against one fake vision model. It compares the two requests (the text, the image part, the role) and the two answers.

## Stability

A built program that compiled before compiles the same. A prompt with an image was refused and now builds. On the interpreter, the request does not change.

## Out of scope

- A streamed prompt with an image stays refused by name natively until the streamed call takes the same positions. This is filed as its own widening.

## Slices

1. This one, held by the test above.

## Widened 2026-12-28: every prompt

An ensemble, progressive stages, an adversarial check and a function call were refused with an image parameter too, on the guess that their requests did not carry it. Reading each path showed they all attach the images by `MessageSegments::attach_images` in native code, as the interpreter does, so that refusal went. No design choice was open: the one rule already ran on every path. The ensemble's choice of models now counts each picture, through `PromptSize`, as the interpreter's choice does. `every_kind_of_prompt_sends_its_image_alike` holds the four on both engines.

A streamed answer was the one path that did not carry the picture: the native stream opened with no images, and a weak answer's `escalate_to` sent the stronger model no messages. The stream now reads the images as the whole-answer call does (`prompt_conversation::images_of`, one reading for both). The escalation sends the conversation with what the answer so far adds as one more user message (`MessageSegments::continued`), fitted to the stronger model's window, which is the turn the interpreter builds from the continuation's text. Considered and not taken: reusing `retry_messages`, which keeps the conversation only when it holds an image, while the interpreter's escalation keeps role messages too.
