# Development sign-in stays on this computer

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`--dev-sign-in` on a built server is refused when `CORVID_HOST` is a name other machines can use.** The flag signs anyone in as any role, so it is meant for this computer only. An address in numbers was checked and a name was not, so with `CORVID_HOST=my-laptop` the page could be reached from the network.

**Who is affected:** anyone who ran a built server with `--dev-sign-in` and a name in `CORVID_HOST`. `corvid serve` was not affected.

**What to do:** use `127.0.0.1` or `localhost`. If such a server was on a shared network, look through what was done on it.
