# A restart keeps the CSRF secret

2026-12-17. Market readiness item 192, filed while fixing 173.

## What was done

`corvid serve` signs each session's CSRF token with a secret. Unless `CORVID_CSRF_SECRET` was set, it made a new secret at every start. A server with a data directory keeps its sessions across a restart, but every token signed before the restart stopped matching. So every signed-in person's next write answered `403` until they signed in again.

Now a server with a data directory and no `CORVID_CSRF_SECRET` keeps the secret in the data directory, `csrf-secret`, made once from 32 random bytes and read back at every later start.

- On Unix, only the server's own user may read the file.
- An empty file is refused by name, with what to do.
- A second server starting at the same moment reads the first one's file instead of writing its own.
- `CORVID_CSRF_SECRET`, when set, still wins.
- With no data directory, sessions are in memory and gone after a restart anyway, so a new secret each start loses nothing.
- A server built with `corvid build --target=server` already refuses to start without `CORVID_CSRF_SECRET`, so it never had this problem.

The authentication guide says so.

## Tested

- `serve_actions::a_restart_keeps_the_csrf_secret_a_signed_in_person_writes_with` (new). It serves twice with a data directory and no `CORVID_CSRF_SECRET`, and a signed-in write passes both times. With the fix taken out, it fails on the first start with `403`, "csrf validation failed".
- Unit tests in `sign_in::context`: the secret is made once and read back, each data directory has its own, the file is private on Unix, and an empty file is refused. 36 sign-in tests and 21 `serve_actions` tests passed.
- Not tested: two servers starting at the same moment, and the file's permissions on Windows (default access rules apply).
