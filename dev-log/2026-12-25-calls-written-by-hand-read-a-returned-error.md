# Calls written by hand read a returned error too

## What it is

A generated TypeScript call receives an action's or a route's returned `Err` as a value. `CorvidClient.upload` and `CorvidClient.request`, which a page calls with a path of its own, still threw it. Both now take the status of the returned error as a last, optional value, and read that answer as the `Err`.

## Decisions

- **The caller passes the status.** These two calls take a path as text, so the client cannot look the route up. Reading any `422` whose body has an `err` as the `Err` is the guess that #1377 removed from the Python client.
- **One status or a list.** Since #1409 a case of an error can name its own status, so both calls take the same `ReturnedErrorStatus` that generated calls pass.
- **Without it, nothing changes.** The `Err` is thrown as a `CorvidError`, as before.
- **The watchlist test is strict now.** It accepted the app's sentence whether the client returned the `Err` or threw it, so it could not tell the two apart.

## Tested

- `scripts/verify_client_package.py`, which CI runs: `upload` and `request`, each with and without the status, and `request` with a list of statuses, in the installed package on Node. It failed before the change. The upload uses a stand-in for the browser's `XMLHttpRequest`.
- `market_watchlist`: the TypeScript program receives the typed `Err` from a running `corvid serve`. The strict check fails when the client's status check is switched off.

## Not tested

- An upload from a real browser.
- A live `409` for a `Conflict`.
