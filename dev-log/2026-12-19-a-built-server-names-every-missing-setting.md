# A built server names every missing setting at once

Fixes #1005, found by an AI tester on 0.2.6-beta.1.

A built server refused to start once for each missing or wrong setting. You fixed one, started it again, and met the next. Each refusal was printed in Rust's debug shape (`Error: Custom { kind: InvalidInput, error: "..." }`).

Now the server checks every setting before it starts, then refuses once with every problem listed, one per line, in plain words:

```
corvid: this server cannot start until these settings are fixed:
  `CORVID_SERVE_DATA_DIR` is not set: ...
  `CORVID_CSRF_SECRET` is not set: ...
  `CORVID_MAX_REQUESTS` is not valid: expected a whole number above 0 (its value is not shown)
  `CORVID_OAUTH_GOOGLE_CLIENT_ID` is not set: the OAuth client id of the `google` sign-in provider
  `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` is not set: ...
```

The sign-in settings come from the route runner, which reads the program's identity block. They are built by one function, `corvid_runtime::sign_in::missing_credentials`, and each line is written by `setting_not_set`. The wrapper gathers the lines, removes repeats, and prints a value that is not valid without showing the value.

Tested:
- `native_routes::a_built_server_names_every_missing_setting_at_once`: one start lists the data directory, the CSRF secret, a wrong number and both OAuth settings.
- The provider start-up test now expects both OAuth settings.
- `build_server` (5 tests): a wrong `CORVID_HANDLER_TIMEOUT_MS` is named, its value is not shown, and there is no debug shape.

Not tested: Windows. The template is the same there.

Filed: the build's own output could list the settings the built binary will need, before anyone runs it. That is on the backend roadmap.
