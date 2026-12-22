# Rotating a connector token keeps it private

Readiness item 202a. Taken after asking Desktop, since the connector commands are in neither session's area. Desktop asked for three things: the old flags' warnings never echo a value; owner-only has a real answer on Windows; and a test checks stdout, stderr and traces for every secret. The proposal is `docs/proposals/rotating-a-connector-token-keeps-it-private.md`.

**What was wrong.** `corvid connectors oauth rotate` took the access token, refresh token and client secret as arguments, where other users of the computer can read them in the process list, and printed the new pair.

**What.**

- The pair and the client's credentials are read from the environment. `connectors_cmd::run::oauth_env_name` holds the names, and `connectors run --mode real` reads through the same function. It used to keep a copy of each name.
- The new pair is written by `corvid_runtime::private_file::write_private`. It creates a staging file in the target's folder and makes it private while it is still empty: `0600` on Unix, and on Windows a protected access list with one entry for the process's own user (`held_upload_windows::restrict_file_to_owner`, next to the private directory code it shares). It then writes the pair and checks the file with `others_can_read`, the check `corvid act --token-file` already uses. Only then is the file moved into place. If privacy cannot be set and checked, nothing is kept, and on any other platform the function refuses by name.
- Without `--out`, the command refuses before the provider is asked.
- The old flags are hidden from help and still work. Each one warns, naming the variable to set without repeating the value. With them and no `--out`, the pair is printed as before.

**Weakness found and fixed.** `ReqwestRefreshHook` returned a refused grant as `Revoked(<the refresh token>)`, whose message reads "bearer token `<token>` has been revoked". The resolver replaced it with the token's id before it reached this command. Any other caller of the hook would still have shown the secret. The new test `a_revoked_grant_does_not_say_the_refresh_token` failed before the fix with exactly that message.

**Weaknesses filed.** 276: the CSRF secret's file and the traces directory are private on Unix only. 278: removing the old flags once the stability period ends.

**Tested, on this Mac.**

- `corvid-cli` `connectors_cmd::oauth`: 8 passed. Five of them are new and use a stand-in token endpoint. They check that the new pair lands in a private file and that nothing else is written. They check that no token or secret appears on stdout, on stderr or in an error, in the new form or the old one. They check that a missing `--out` is refused before the endpoint is reached, that a refused grant writes nothing, and that a missing variable is named.
- `tests/connectors_cmd.rs`: 8 passed. The new test runs the binary in both forms and checks stdout and stderr for six secrets.
- `corvid-runtime` `private_file`: 3 passed. `corvid-connector-runtime --lib`: all passed.

**Not tested.**

- The Windows access list was not run here, since this Mac cannot. CI's Windows job now runs `cargo test -p corvid-runtime --lib private_file`, whose test checks the written file with `others_can_read` on whichever system it runs.
- No rotation was run against Google or Slack.
- No trace check was needed, because the rotation path records none.
