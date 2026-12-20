# A built program keeps `Secret` columns

A table with a `Secret` column now builds with `corvid build`, and with every other native target. Before, the build refused it. A credential your program keeps, such as an API key a user gave it, is stored sealed in a built program as it is under `corvid run`: encrypted with the database's data key and bound to its table, column and row. The database holds only ciphertext.

The two engines share one sealing. A row that `corvid run` or `corvid serve` stored, a built program reads, and the reverse. `corvid migrate rekey` moves rows a built program sealed to a new key. A missing key, a key that is not 32 bytes, a value copied to another row and a key made by `decode_base64_after` are refused in the same words by both, and the key is never quoted.

Still refused by name in a built program: a column holding an `Embedding` or a `Grounded` value, a `grounded` table, and `nearest`.
