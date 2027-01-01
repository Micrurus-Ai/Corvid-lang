# What an approved request returned is said in words

## Fixed

- **The reviewer and the person who asked read what a request returned, in words.** An action that returns a `Result` showed them `{"ok":"Rucksack was given back","tag":"ok"}`. They read "Rucksack was given back".
- **A request that was approved and then returned an error says so** on both pages: "The request ran. It returned an error: Item 3 was already given back". Only the JSON said it.

What a program is answered has not changed.
