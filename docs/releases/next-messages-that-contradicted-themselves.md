# Messages that contradicted themselves

## Fixed

- **A type of your own that hides a built-in is told apart from it.** With a type of your own called `Refused`, returning what `Person.name.check(name)` gives was told "declared `Result<String, Refused>`, but the body returns `Result<String, Refused>`". The message now says which of the two each is, and to give yours another name.
- **The example amount in a schema is one its rule takes.** An assistant, and a client made from the OpenAPI document, read "such as "19.99"" of a `Decimal` held to `between(100, 500)`. It now reads "100".
- **A grant whose body is not JSON is told where it stops being JSON,** as an action's body is.
