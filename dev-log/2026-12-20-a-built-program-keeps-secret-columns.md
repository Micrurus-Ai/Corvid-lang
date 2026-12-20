# A built program keeps `Secret` columns

**What.** The first widening of native tables ([sealed columns in native code](../docs/proposals/sealed-columns-in-native-code.md)). Until now a native build refused a table with a `Secret` column, and so did the runtime when such a table registered. Now a built program seals and opens one through the code the interpreter uses.

- **The sealing is in the runtime** (#1064). `corvid-runtime/src/tables/sealed.rs` holds the bound context, sealing and opening. The interpreter keeps only the wrappers that read its own values. Tests pin the bound bytes and open a value sealed with the bytes used before the move.
- **A write.** A value that holds a `Secret` is encoded by `corvid_json_encode_stored` (`SecretForm::Stored`): each secret is its text, and a key with no text is a marker object. `table_write` seals each sealed column with the table's keyring, bound to the row's key, before anything stores or records it. The marker is refused with the interpreter's sentence, which now lives in one constant.
- **A read.** `sealed_json_from_row` reads the row's key from its plain columns and opens each sealed column. The table's answer decoder then builds a `Secret` object from the text, which only a sealed column can be.
- **One loop.** `row_from_json` and `json_from_row` are now the sealed versions without a keyring, so there is still one loop over a row's columns.
- **Refusals lifted.** In `corvid_ir::table_not_native` and the runtime's `not_native`.

**Decided.**
- **The secret's text crosses as JSON inside the process.** It goes from the native value to the runtime in the argument string, and back from the opening into the `Secret` object. It is not logged, and a table with a sealed column is never recorded, a rule both engines already shared.
- **The alternatives were refused.** Native code calling a seal export per field would build the bound context in two places. A pointer written into the row's text would be JSON no reader could check.
- **A missing key's sentence stays as the interpreter wrote it.** `Sealing::for_table` gives the interpreter's words for a table with no key, and the key store's for a key that is not set or not 32 bytes.

**Tested.**
- New, `crates/corvid-driver/tests/native_sealed_columns.rs`, on SQLite and on Postgres when `CORVID_TEST_POSTGRES_URL` is set. Every built run also checks that its allocations equal its releases.
  - A row sealed by the interpreter is opened by a built program, and the reverse, with the database holding `corvid:v1:` ciphertext and not the token.
  - A value moved to another row, or to another column, opens on neither engine, and the built program says what the interpreter says.
  - A key that is not set, or is not 32 bytes, stops both by its name without quoting it.
  - Rows a built program sealed are rekeyed by `corvid migrate rekey`'s function and read by a built program with only the new key.
  - A key made by `decode_base64_after` is refused by both with one sentence, and nothing is stored.
- `native_table_reads.rs` now holds that such a table is native, and the runtime's registration test that a sealed column is not refused.
- All of `corvid-runtime --lib`, `corvid-codegen-cl`, `corvid-driver` and `corvid-ir`; `cargo check --workspace --all-targets`.

**Not tested.**
- Postgres on this machine. The new file is added to CI's `postgres-tables` job, which runs it with `CORVID_TEST_POSTGRES_URL` set.
- A built server or job runner with a sealed column. They call the same table exports and the same encoder, but no test drives a sealed column through one.
