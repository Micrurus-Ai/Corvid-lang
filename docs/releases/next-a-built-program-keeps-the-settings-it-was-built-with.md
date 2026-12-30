# A built program refuses a corvid.toml it was not built with

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Changed

**A built program refuses to start when the `corvid.toml` beside it is not the one it was built with.** Building a second program into the same folder replaced the first program's `corvid.toml`, and the first program then counted its `@budget` at the other program's prices without saying so. It now says the file changed after the build. A program built with no `corvid.toml` refuses one that has appeared since, and a program built with one says when it is missing.

**Who is affected:** anyone who edits the `corvid.toml` beside a built program instead of building again, or builds several programs into one folder.

**What to do:** build the program again, or name the settings file it should use with `CORVID_CONFIG=path/to/corvid.toml`. A file named this way is used as it is.
