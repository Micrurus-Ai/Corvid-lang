# A built program stores and reads embedding columns

`corvid build` now builds a program whose tables hold `Embedding<m>` or `Option<Embedding<m>>` columns. Before, it refused the program with "holds an `Embedding`, which native code does not store yet".

A built program writes and reads those rows (`insert`, `add`, `save`, `delete`, `get` and a query's rows) as `corvid run` does. Each vector is stored with the identity of the model that made it and read back only for that model. The stored form is the same on both engines, so a database one wrote is read by the other.

An optional vector that was set is now read back on the interpreter too. Before, inserting such a row failed.

A vector still never leaves the server: a route, an action, a tool and `to_json` have no form for one.

Not yet in a built program: `nearest`, which is refused by name and runs with `corvid run` and `corvid serve`. It comes next. A reversible action that writes to a table with an embedding column cannot be undone yet, on either engine.
