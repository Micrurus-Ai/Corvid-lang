# 2026-12-03: Finish a key rotation with `corvid migrate rekey`

**What shipped (K4b of [encryption at rest](../docs/proposals/encryption-at-rest.md)).**
- **The command:** `corvid migrate rekey <program> [--dry-run] [--batch 500]`. After a rotation declares `previous:`, it seals every row still under the previous key again under the current one. It reports the count per table and says when a database's `previous:` key can be removed. `--dry-run` only counts.
- **Driver:** `corvid_driver::sealed_tables` lists every table with `Secret` columns, across imported modules, in the form table operations use.
  - `corvid_ir::ir_database` is now public, so this list is built by the same function the lowerer uses, not by a copy.
- **Interpreter:** `corvid_vm::rekey_table` runs the rekey through the interpreter's own table bridge. `row_value` opens each row with the keyring, `value_row` seals it under the current key, and `table_save` writes it under its revision. No sealing or context logic is repeated outside the bridge.
- **Crypto:** `Keyring::previous_id`.

**Design choices.**
- **The database finds the rows.** Every sealed value begins `corvid:v1:<key id>:`, so a `starts_with` filter on the sealed columns selects exactly the rows still under the previous key.
  - Each batch re-runs that filter. That needs no paging cursor, works for composite keys, and makes the command safe to stop and run again.
  - The filter goes through the same `TableFilter` and SQL dialect queries use, on both engines.
- **Never overwrite a newer write.** Each save checks the row's revision. A row saved by another writer meanwhile is counted and left alone, because that write already sealed it under the current key.
  - A batch where no row moves stops the command with an error instead of retrying forever.
- **Deploy first.** A server still running the program from before the rotation would keep sealing under the old key. The reference says to deploy the rotated program everywhere before rekeying, and the command checks again until no old-key row remains.
- **Three tiers:** nothing changes for the frontend or for an assistant. Rows read the same under either key; rekey only changes which key is needed to open them.

**Tests:**
- `a_rekey_moves_every_old_row_to_the_current_key`, on SQLite and Postgres, with a batch of 2 over 3 rows:
  - the dry-run count;
  - every row then under the new key;
  - a second run that finds nothing;
  - a program without `previous:` that reads every row.
- The CLI tests `migrate_rekey.rs`: a database with no previous key, and a program with nothing sealed.

**Next:** K5, durable sign-in tokens stored under the identity database's key.
