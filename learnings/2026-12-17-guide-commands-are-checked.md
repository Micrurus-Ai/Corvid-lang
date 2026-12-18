# Every command in the guides is one `corvid` takes

2026-12-17

A `corvid ...` command shown in the README, the book, the guides, the reference or these learnings is now checked against the command line `corvid` really has. A test parses each one with the same definition the binary parses with, so a command, subcommand or flag that does not exist, a missing required flag, or a value passed in the wrong place fails the build, naming the page and line.

The first run found 46 commands that `corvid` would have refused. The pages now show what works:

- Webhooks are verified with `--header "X-Hub-Signature-256=..."` and `--body-file`, and a provider that signs a timestamp (Slack) needs `--within-seconds`:

  ```sh
  corvid connectors verify-webhook --provider github \
      --header "X-Hub-Signature-256=$X_HUB_SIGNATURE_256" \
      --body-file webhook-body.json \
      --secret-env GITHUB_WEBHOOK_SECRET
  ```

- An OAuth sign-in starts with `corvid connectors oauth init gmail --client-id <id>`.
- A connector runs with `corvid connectors run --connector gmail --operation search --scope gmail.search`.
- A library is signed with `corvid build <file> --target=cdylib --sign <key>` and checked with `corvid receipt verify-abi <library> --key <public-key>`.
- Every `corvid approvals` command names its `--tenant`; `export` takes `--since-ms`.
- `corvid contract list --json` is the machine-readable list.

Where a page described something not built, it now says so: benchmarking your own program from the command line, comparing a connector's mock, replay and real results side by side, and finishing an OAuth sign-in from the command line.

A command written as a summary still reads as one line: `--format mermaid|json` and `[--dry-run]` are checked as each form they stand for.
