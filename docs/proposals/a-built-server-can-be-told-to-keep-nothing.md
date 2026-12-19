# A built server can be told to keep nothing, in one word

Status: proposed 2026-12-19. Replaces the backend and AI roadmap item "A built server that signs people in does not start without a data directory; `corvid serve` does", which read a deliberate difference as a gap.

## The difference today

```corvid
identity:
    providers: [github]
    provisioning:
        first_login: invited

route GET "/me" requires signed_in -> String:
    return who.name
```

`corvid serve app.cor` runs this with nothing else set. Sign-ins, approvals and held requests are kept in memory, the CSRF secret is a random one made for the process, and the start line says so: "sign-ins, approvals and held requests are kept in memory and end when this server stops (set CORVID_SERVE_DATA_DIR to keep them)".

`corvid build --target=server` builds the same program, and the binary refuses to start until `CORVID_SERVE_DATA_DIR` and `CORVID_CSRF_SECRET` are set, and names them.

These two differ on purpose. `corvid serve` is the development server and says what it does not keep. A built server is what people deploy. Whether pending approvals and every session survive a restart has a security and data consequence, with two reasonable policies: kept on disk, or gone when the server stops. Under [No hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy), a built server must not pick one silently. Its refusal is the forcing function, and it stays.

What is missing is a way to *choose* the second policy. A person trying a built server on their own machine has to make a directory they do not want, and has no word for "keep nothing".

## The design

The state a built server keeps is declared, never defaulted. One of two settings:

- `CORVID_SERVE_DATA_DIR=<path>`: kept in that directory, as today.
- `CORVID_SERVE_STATE=memory`: kept nothing past this server. The server makes a private directory for its own lifetime, hands it to every runner, removes it when it stops, and prints `corvid serve`'s start line, from the one function both servers call.

With neither set, the server refuses as now, and the refusal names both choices:

```
this server cannot start until these settings are fixed:
  where sign-ins, approvals and held requests are kept is not set: set `CORVID_SERVE_DATA_DIR` to a directory to keep them, or `CORVID_SERVE_STATE=memory` to keep them only while this server runs
```

Both set is refused too, naming both, since they say opposite things. Any other value of `CORVID_SERVE_STATE` is refused with its allowed value.

The CSRF secret follows `corvid serve`'s rule: `CORVID_CSRF_SECRET` when set; otherwise the one kept in the data directory (`kept_csrf_secret`). With `memory`, that is the private directory, so it lasts as long as the server. With a set directory and no secret, it is kept there and read back by every later start, as serve does with a directory.

### The private directory

- Created with `create_dir`, which fails if the path exists, so nobody can plant one first; `0700`, so only the server's user reads it. The secret file stays `0600`.
- Named for the server and its process id, under the system's temporary directory.
- Removed when the server stops: at `CORVID_MAX_REQUESTS`, and on SIGTERM and Ctrl-C, which the built server today does not catch. It will catch them and stop gracefully, finishing the requests in flight. A crash or SIGKILL leaves the directory; it is readable only by its user.

### Alternatives considered

- **A private directory by default, with no setting** (this proposal's first draft). Rejected: it makes "everything is lost on restart" a default nobody chose, on the deployed artifact. Raised by the session that owns `corvid serve`, and right under rule 6.
- **`corvid serve` requires the directory too.** Rejected: serve is the development server; requiring a setting to try a program locally is friction, and serve already says what it does not keep.
- **The built server keeps sessions in its own process and answers runners over a pipe.** Rejected: a second store with its own protocol. The directory store every runner already reads is the one store (rule 7).
- **A flag, `--keep-nothing`.** Rejected: every other setting of a built server is an environment variable, read the same way in a container; one obvious way.

## Three tiers

- **Backend:** one session store and one rule for where it lives; the choice is the operator's, in words.
- **Interface:** sign-in pages behave the same either way; the start line tells the person what is kept.
- **AI:** an assistant acting through declared actions as a signed-in person gets a session that lasts exactly as long as the operator chose; nothing new is exposed.

## Both servers

`corvid serve`'s answers do not change by a byte. Its start line's words move into `corvid-runtime` in a pure move, agreed with the session that owns serve, so both servers print them from one function. The test starts the same signed-in program under `corvid serve` with no directory and as a built server with `CORVID_SERVE_STATE=memory`, signs in on each, compares a signed-in route's answers and the start lines, and checks the private directory is gone after the built server stops. A second test holds each refusal: neither set, both set, an unknown value.

## Slices

1. Move the start line's words into `corvid-runtime` (pure move).
2. `CORVID_SERVE_STATE=memory`, the refusals, the CSRF rule, graceful stop on SIGTERM and Ctrl-C, and the tests. The deployment guide names both settings.

## Not covered

- A directory left by a crash is not cleaned at the next start.
- Several replicas of a built server still need a shared `CORVID_SERVE_DATA_DIR` and `CORVID_CSRF_SECRET`, as before.
