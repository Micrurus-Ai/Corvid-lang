# 2026-12-04: A kept sign-in token survives a restart, sealed under a declared key (C3a)

**What shipped (user credentials C3a, encryption at rest K5).** Proposed in #207 on 2026-12-03 and built after a working day without objection.
- **The key.** An `identity` block declares `encryption: key(secret("IDENTITY_DATA_KEY"))`, with `previous:` while rotating. This is the same form a `database` block uses, read by the same parser.
- **Required with `keep_token:`.** A provider that keeps its token without the key is `E0732`, whose hint gives the line to add and points to `corvid keys new`. Where a person's credential is stored is written in the source, never chosen by omission.
- **Read at start.** `corvid serve` reads the key, and its previous one, when it starts (`Runtime::identity_keyring`), so a missing key stops the server by name. The key reader now names its owner in messages: "database `billing`" or "identity `users`".
- **Stored sealed.** With a data directory, each kept token is stored in `kept_tokens.sqlite`, sealed to `<provider>/<person>` (`KeptTokenStore`). A restart, or another instance sharing the directory, reads the same token. A token copied to another person's row does not open, and after a rotation it still opens under the previous key.
- **Deleted on sign-out.** Signing out of a person's last session deletes their tokens (`SessionAuthRuntime::has_live_session`). Before this slice a kept token died with the process; now that it persists, it never outlives the person's last session.

**As built, compared with the proposal:**
- the store is its own file beside `auth.sqlite`, not a table inside it;
- there is no separate "revoke a person" operation yet, so sign-out is where tokens go;
- a server without a data directory keeps tokens in memory, as it keeps its sessions.

**Breaking:** a program with `keep_token:` must add the key line. The release notes say so.

**Tests:**
- `a_stored_token_survives_a_restart_and_only_its_person_reads_it`: sealed on disk, read by a fresh store, a token copied to another person refused, read under the previous key, forgotten.
- `keeping_a_token_needs_the_key_it_is_stored_under`.
- Grammar drift evidence for the identity `encryption:` item.

**Next:** C3b, `keep_token: scopes(...), refreshed`.
