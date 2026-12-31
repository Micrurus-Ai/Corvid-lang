# A NUL in text names its column

## Fixed

- **Saving text with a NUL character to PostgreSQL says which column and what to do.** A model's answer or a Python function's result can hold one, and the write failed with "invalid byte sequence for encoding "UTF8": 0x00". The failure now names the column and the table, and gives the line that takes the character out: `text.replace("\0", "")`. A query that compares with such text says the same without a column. SQLite stores such text, as before.
