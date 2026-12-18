# Check an example before downloading a model

Run `cargo test -p corvid-driver --test book_snippets_compile` to check the [local model examples](../docs/reference/local-models.md). The test supplies model declarations in memory. A call that gives the scorer seven numbers fails because it expects eight.

To run the example yourself, use the model named in the import and its full hash. The test cannot tell whether a particular download has the expected inputs or gives the answer you want.
