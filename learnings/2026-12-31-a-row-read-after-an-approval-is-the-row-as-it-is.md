# A row read after an approval is the row as it is

A request that reads a row before an `approve` and reads it again after gets the row as it is after the approval. Before, the second read could answer with the row as it was when the request was asked. To pay whoever holds an account when the money moves, read the account after the `approve`. See [approve](../docs/book/08-approve.md).
