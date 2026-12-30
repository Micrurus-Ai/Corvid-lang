# Text with a NUL character is refused

A request whose text holds a NUL character (the character with the number 0) is answered `400` under the field's name, on both servers and with either database. You write nothing for it. Before, PostgreSQL made such a request a `500`, and SQLite stored it.
