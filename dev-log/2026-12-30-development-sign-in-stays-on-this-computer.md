# Development sign-in stays on this computer

An automated review of #1126 found that `--dev-sign-in`, which signs anyone in as any role, could be reached from the network on a built server. It was merged without an answer.

The flag is refused on an address other machines can reach. That was asked only of an address written in numbers. A built server also takes a name (`CORVID_HOST=my-laptop`), which was let through unread, so the page listened on the network. The page also checks the `Host` a request names, but whoever sends a request writes that. `corvid serve` takes only addresses in numbers and was not affected.

## What changed

- A name is refused unless it is `localhost`. Which address any other name stands for is the network's to say.
- A built server asks about the address it was told and the one the system gave it, so a `localhost` that stands for another address is refused too.

## Tested

On Linux: a built server started with the flag on this machine's own name refuses to start, and the rule itself is held for names, for `localhost` and for addresses. Not tested: Windows and macOS.
