# A character is written by its number

## New

- **`"12\u{a0}zł"` is a text with a no-break space in it.** `\u{...}` names any character by its Unicode number, one to six hexadecimal digits. A failed test shows a character nobody can see this way, and what it showed could not be written back.

## Fixed

- An escape Corvid does not have (`E0004`) is told the ones it has.
