# A background job built to native code can use your tables

2026-12-18

A job runner built with `corvid build --target=jobs`, which `corvid jobs run` uses with `[jobs] run = "native"`, now reads and writes table rows: `get`, `insert`, `add`, `save` and `delete`, with each conflict. Each job gives the same outcome as on the interpreter. Before, the build refused the program.

A job that reaches a table its database does not hold now says so: "table `Note` does not exist in its database yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`". It used to say, wrongly, that the table was created before its key was declared `numbered`. The new words appear on the interpreter, in a built program and in a job runner.

A library built from Corvid still refuses a table operation.
