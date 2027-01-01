# What five testers were told wrongly

## Fixed

- **A `choice` written with the bars of a `type`** is told that its options stand without them, and **an option's value with no name**, `Banned(String)`, is told to write `Banned(reason: String)`. Each is told once (`E0065`). They were followed by up to ten errors about the rest of the program.
- **A Python file that does not parse** is named in a whole sentence when the program starts.
- **A built server without its Python plugin** is told to copy `target/lib/` beside `target/bin/`. It was told to reinstall Corvid on a machine that does not have it.
- `corvid build --target server` no longer ends with a compiler warning about code Corvid wrote.
- The help of `E0603` says what Corvid's queries take for now. It said that a database cannot compare two columns.
