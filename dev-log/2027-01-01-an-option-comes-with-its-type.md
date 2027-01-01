# An option comes with its type

Found while writing a test of imported types: `import "./kinds" use Fail, Down`, where `Down` is one of the cases of `Fail`, got two errors and neither was true. One said this file also declares `Down`. The other said `Down` is private and should be marked `public`, which a case of a type cannot be. `use Down` alone got the second. Someone who comes from a language that imports cases by name writes this first.

**Decision: still an error, and one that is right.** Importing the type brings its cases, so naming one adds nothing, and accepting it would give one import two spellings. `E0348` says that `Down` is part of `Fail` and comes with it, and the help says what to write: take the name out, or write `Fail` in its place.

**Left:** two different types that each bring a case of one name keep `E0329`, which is true of them.

**Tested.** On Linux: a case named before its type, after it and alone, each with one error and its help, and the program the help describes compiles; the tests of names from another file, imported choices, the resolver, the checker, the error reference and messages. **Not tested:** the editor and the playground, which show the same error.
