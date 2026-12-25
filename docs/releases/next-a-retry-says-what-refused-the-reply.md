# A retry says what refused the reply

This page is the record the next release's notes copy under its own heading, because the words a model reads on a `with repair N` retry changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A prompt with `with judged "..." min X` and `with repair N` asks the model again when the judge scores its answer below the floor. That retry told the model "It failed schema validation:", which did not happen: the answer fitted its type, and a judge refused it. The retry now says so, on the interpreter and in a built program.

For a judge that scores 0.80 against a floor of 0.9:

- before:

  ```text
  It failed schema validation: prompt `summarise`: judged guard failed — score 0.80 is below min 0.9 for criteria "contains no names"
  Respond again, matching the required schema exactly.
  ```

- now:

  ```text
  A judge refused it: prompt `summarise`: judged guard failed — score 0.80 is below min 0.9 for criteria "contains no names"
  Respond again, with an answer the judge will accept.
  ```

A reply that does not fit the prompt's type, or breaks a field's rule, is retried with the same words as before.

A model now reads different words when a judge refused its answer. What is accepted or refused, and how many retries are made, are unchanged.

## Who is affected

A tool, test or log reader that matches the text of a recorded retry for a reply a judge refused.

A trace, a recorded answer in `answers/`, or a durable job's journal written on an earlier release, holding such a retry in the old words, still matches it: each matches a retry by the prompt's text and the reply that was refused, not by the words that say what refused it.

## What to do

Nothing, unless you match the retry's text yourself. Then read the new words.
