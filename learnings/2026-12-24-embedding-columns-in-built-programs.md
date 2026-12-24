# A built program stores, reads and searches embedding columns

`corvid build` now builds a program whose tables hold `Embedding<m>` or `Option<Embedding<m>>` columns. Before, it refused the program with "holds an `Embedding`, which native code does not store yet".

A built program writes and reads those rows (`insert`, `add`, `save`, `delete`, `get` and a query's rows) as `corvid run` does. Each vector is stored with the identity of the model that made it and read back only for that model. The stored form is the same on both engines, so a database one wrote is read by the other.

An optional vector that was set is now read back on the interpreter too. Before, inserting such a row failed.

A vector still never leaves the server: a route, an action, a tool and `to_json` have no form for one.

A built program also runs `nearest`. Both engines rank through the same code, so a search gives the same rows, in the same order, with the same scores.

Not yet: a reversible action that writes to a table with an embedding column cannot be undone, on either engine.
