# A prompt's imported type is asked for as the type it is

This page is the record the next release's notes copy under its own heading, because what a correct program does changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A prompt whose answer, or one of whose parameters, is a record or a choice declared in another file is now asked for as that type. Before, the model was told only that the answer is "an object", with none of its fields or options.

Three things follow for a program that worked before.

1. **A live model's answers can differ.** The model now sees the fields and options it must answer with, so it is held to them, as it already was for a type declared in the same file. A program that got a usable answer by luck gets one by description.
2. **A budget counts the real description.** The description of the type is part of what a call sends, and `@budget` counts it. For an imported type it was counted as 17 bytes. A budget that held only on that undercount is now refused when the program is checked, with the usual message naming the call and the bound.
3. **The line to paste for an unrecorded question is one the prompt accepts.** With recorded answers, the notice for a question nobody recorded gave `"answer":{}` for an imported choice, which the prompt then refused. It now gives the first option, as it does for a choice declared in the same file.

## Who is affected

A program with a `prompt` whose return type or parameter type is imported with `use`, under another name with `use ... as`, or through a module alias, and which either calls a live model or declares a `@budget` close to what its calls cost.

## What to do

Nothing, in most programs. If `corvid check` now refuses a budget, raise it to what the call really sends, or shorten the type. If a recorded answer for such a prompt was written as `{}` to work around the old notice, replace it with one of the type's options.

## Recorded runs still replay

A trace written by an earlier release records the old description for an imported type. Replay accepts it where a record or a choice now stands, so those traces replay as before. Everything else about a call's type is still compared exactly.
