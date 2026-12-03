# 2026-12-03: Rotate a database's data key without losing a row

**What shipped (K4a of [encryption at rest](../docs/proposals/encryption-at-rest.md)).**
- **Grammar:** `encryption: key(secret("NEW"), previous: secret("OLD"))`. The `previous:` form was already in the agreed proposal, and K2 refused it by name until now. One previous key at a time; a third key is refused, saying to finish one rotation first.
- **`corvid-crypto`:** a `Keyring` holds the current key and at most one previous key. It opens a value by the key id the value already carries, so a read never tries both keys, and it seals only under the current key.
- **Runtime and interpreter:** `Runtime::data_keyring` reads both keys, each cached as before. The table bridge seals writes under the current key and opens reads through the ring.
- **Startup:** `corvid serve` and the program requirements list the previous key as well, so a missing old key stops the server by name instead of failing on the first old row.
- **`corvid keys new`:** prints a fresh 32-byte key in base64 from the operating system's random source.
- **Refusal:** a value under a key the program does not hold names that key's id and now says to declare the old key `previous:`.

**Design choices.**
- **The key is picked by id, not by trial.** Every sealed value already names its key, so trying keys in turn would only hide a wrong key behind a tamper error.
- **One previous key.** Two rotations in flight make it unclear which rows are safe to forget. The compiler refuses a third key instead of growing a list.
- **A read does not rewrite.** Resealing on read would turn every read into a write, breaking read-only replay and the effect a read declares. Moving old rows is `corvid migrate rekey` (K4b), a declared migration step.
- **Three tiers:** the backend holds both keys. The frontend sees nothing new, since sealed columns never reach forms or client types. An assistant reading a row through a declared action gets the same value under either key.

**Found and fixed:** encrypted columns had no user reference; K2 and K3 shipped with only the proposal and the grammar. The tables reference now has a "Sealed columns" section covering declaring, what is refused and why, startup, replay and rotation, and the database settings table lists `encryption:`.

**Tests:**
- `a_previous_key_reads_old_rows_while_writes_use_the_current_key` on SQLite and Postgres: an old row reads, a new row is under the new key, a read does not reseal, and a program without the old key is refused with its id.
- `a_rotation_names_one_previous_key`: accepted, a third key refused, and an unnamed second key refused.
- The keyring unit test in `corvid-crypto`.
- Grammar drift evidence for `tables_and_databases` now carries `previous:`.

**Next:** K4b, `corvid migrate rekey`.
