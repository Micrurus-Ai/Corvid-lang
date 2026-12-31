# A job refuses an argument with no JSON form by its type

A job whose agent takes a value no JSON can carry is refused at that argument, in the same words on `corvid jobs run` and in a job runner built with `corvid build`. Examples are a search result (`Ranked<Note>`) and a `Caller`. Before, a built runner read a search result as a record and ran the job.

An argument that holds such a value below itself, such as `List<Ranked<Note>>`, is read by the interpreter: `[]` decodes, and an item is refused at its place (`found[0]`). A built job runner does not read one yet. It refuses the job by name, saying to run it on the interpreter.
