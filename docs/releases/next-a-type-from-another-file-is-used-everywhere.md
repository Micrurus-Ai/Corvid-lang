# A type from another file is used wherever one of this file is

## Fixed

- **A connector takes types from another file:** the error type of `on failure` and `on status`, and the record of `query` and `multipart`. Each was refused, with a message that was not true.
- **`Point { x: 1, y: 2 }` and `Point { x: 5, ..p }` build a record from another file.** The name was said not to be a type.
- **An `adversarial:` prompt takes an adjudicator that answers with a record from another file.**
