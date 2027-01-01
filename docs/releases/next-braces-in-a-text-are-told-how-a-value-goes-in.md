# Braces in a text are told how a value goes in

## New

- **`"hi {name}"` outside a prompt is a warning** (`W0219`) when `name` is a name the line can read. It printed the braces and said nothing. The warning writes the line that puts the value there: `"hi " + name`, or `count.to_string()` for a value that is not text.

It stays a warning: a program with such a text still compiles and does what it did. Nothing is said where the program fills the text itself, as in `"hi {name}".replace("{name}", name)`. To write the braces on purpose, split the text: `"hi {" + "name}"`.
