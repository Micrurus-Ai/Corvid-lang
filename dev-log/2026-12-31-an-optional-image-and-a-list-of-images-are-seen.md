# An image that may be left out, and a list of images, are seen

Readiness item 1197.

## What was wrong

Only a parameter that is a `PromptImage` itself was sent as a picture. An `Option` or a `List` of them was placed in the prompt's text as its records, each file whole in base64. The model saw no picture, and the text was long and paid for.

## Decisions

- **One rule for which arguments hold pictures,** `corvid_ir::sent_as`, read from the parameter's type by the interpreter and by native code. Each had its own rule: one read the value, the other the type. The cost bound reads the type as it is written, before it is checked, so it has a form of the rule of its own, which names this one.
- **One reading of the argument,** in the runtime (`PromptImage`): which pictures it holds, how many, and what stands for them in the text. Native code calls it with the JSON it already records for the call.
- **The text says `[image]` for each picture, `null` for one left out and `[]` for an empty list.** `null` and `[]` are how any absent value and any empty list read in a prompt.
- **A list counts the most its `where` allows,** and without one the bound is unknown and says what to write. It is said even when the template does not place the list, because its pictures are sent all the same.
- **An older recording still replays.** The stability page promises it for every release from 0.2.0 on, and the first version of this change broke it: the recorded text held the file, and today's says `[image]`. The arguments are recorded whole, so a replay reads the older text as today's is written and compares that. Tried on a trace the build of 30 December wrote: refused before this, replayed after it. So does one with a repair's retry, role messages, a picture its text does not place, and a picture beside a list that holds the same one; a review found the last two still refused. That trace also showed what a unit test had missed: a prompt with no messages of its own is recorded with a `[user]` label once it sends a picture.
- **Recorded answers refuse such a prompt by name,** as they do any prompt that sends an image: they have no key for a picture. Filed as 1211.
- **A program that compiled still compiles.** What it sends changes, and the release note says so under "What changed meaning". Keeping the old request was not considered worth a switch: nobody can have wanted a file's base64 read as words.

## Not done

An image inside a record (`type Room: photo: PromptImage`) is still placed in the text. The guide says so. It is filed as 1207.

## Tested

On Linux (WSL): one program sends a picture, none, two of a list and an empty list to a fake model, from `corvid run` and as a built program, and both send the same messages. The build of 30 December, given the same program, wrote both files into the text. The other image tests pass, with the choice of the cheapest model now covering an image left out and a list on both engines, and so do the cost rule's tests and the interpreter's prompt tests.

## Not tested

A real provider, and Windows and macOS before the pull request's own run. A built program replaying an older recording: it reads recordings through the same function.
