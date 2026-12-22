# Rotating a connector token keeps it private

Readiness item 202a. `corvid connectors oauth rotate` took the current access token, refresh token and client secret as arguments, then printed the new pair. On a shared computer, arguments can be read by other users in the list of running programs, and they stay in a shell's history. Printed tokens end up in terminals, CI logs and screen shares.

## The design, in use

```sh
export GMAIL_ACCESS_TOKEN=... GMAIL_REFRESH_TOKEN=... GMAIL_CLIENT_ID=... GMAIL_CLIENT_SECRET=...
corvid connectors oauth rotate gmail --token-id inbox --out gmail-tokens.json
# rotated the gmail token `inbox`; the new pair is in gmail-tokens.json, which only you can read
```

- **Secrets come from the environment**, under the names `connectors run --mode real` already reads. One function holds the names, and both commands call it.
- **The new pair goes to the file `--out` names.** The file is made private while it is still empty: `0600` on Unix, and on Windows an access list that lets in only its owner. It is checked with the same `others_can_read` that `corvid act --token-file` uses before the file is kept. If privacy cannot be set and checked, nothing is written. A file already there is replaced in one step.
- **Without `--out`, the command refuses before it asks the provider.** A provider may retire the old refresh token when it issues a new one, so a pair with nowhere to go would be lost. Where the pair goes is a decision about where a secret lives, so the source of the command (its arguments) has to state it. Nothing picks a default (AGENTS.md, no hidden defaults).
- **The old flags keep working**, as `docs/stability.md` asks of a renamed flag. Each gives a warning that names the variable to set and never repeats the value. With the old flags and no `--out`, the pair is still printed for callers that read it. The removal is filed as readiness item 278.

## Alternatives considered

- **Read the secrets from standard input.** This is private, but it doesn't fit how the command is used: in a script next to `connectors run`, which already reads the environment. Two ways to give the same credential would break "one obvious way".
- **Print the new pair by default, and write a file only when asked.** This keeps the leak as the default.
- **Write into a default location, such as `~/.corvid/tokens/`.** That is a hidden default for where a secret lives, and the operator's own store (a vault, a CI secret) is usually somewhere else.
- **An encrypted token store.** That is the runtime's production path, and a larger piece of work. The file is the honest step that runs today: owner-only, checked, and named by the operator.

## The three tiers

- **Backend.** The connector runtime's refresh hook no longer puts the refresh token into a refused grant's error, whose message reaches people and logs.
- **Interface.** Nothing yet: a page does not rotate connector tokens.
- **AI.** Nothing is exposed. An assistant cannot reach this command through declared actions, and no token reaches a trace.

## Native and interpreter

This is a command-line tool, not something a program runs (AGENTS.md, "a tool is not a feature"). `corvid_runtime::private_file::write_private` is in the runtime, so a built program and `corvid serve` can use it. Readiness item 276 files the two places that need it next: the CSRF secret and the traces directory, which are private on Unix only.
