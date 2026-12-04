# 2026-12-03: Call a signed-in action from the command line

Make a grant for yourself on the running server (`POST /__delegations`, naming the action with `allow`), save its token in a file only you can read, and call:

```sh
chmod 600 grant.txt
corvid act --server https://app.example --token-file grant.txt move_card --card 3 --to Done
```

The server holds the call to the grant and to your own authority at that moment.
- The token is sent only over `https`, or to this machine.
- A token file other users can read is refused.
