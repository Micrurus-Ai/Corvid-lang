# A built server serves a project's assets and the page script

A web project keeps its images, fonts and other public files in an `assets/` folder beside `src/`. `corvid serve src/main.cor` serves each at `/assets/<name>`. A server built with `corvid build src/main.cor --target=server` now serves them too, with the same answers:

```text
shop/
  src/main.cor
  assets/logo.png      -> GET /assets/logo.png
  assets/notice.txt    -> GET /assets/notice.txt
```

The built server carries the files inside its binary, so the folder it is built into is all a deploy needs.

Both servers also cache each file the same way. Every asset carries an `ETag` and `Cache-Control: no-cache`, and a browser that sends the `ETag` back in `If-None-Match` is answered `304` with no body. A page that loads ten images fetches none of them again on the next load.

`/.well-known/corvid/stream.js`, the script a `std:ui` page that streams loads, is served by a built server too, so a streaming page works from either server.

Two routes are refused, by both servers, in the same words:

- a `GET` route at an asset's address: `GET /assets/notice.txt is already declared and cannot serve a public asset`;
- a `GET` route at `/.well-known/corvid/stream.js`: `route path ... is reserved for the browser streaming module`.

Which files count as assets, and their media types, are decided once, in `corvid_runtime::web_assets`, which both servers call. The caching rule is decided once, in `corvid_runtime::asset_cache`, which `corvid serve` calls and the built server carries as source.

Corvid's look, the icon and the compiled scripts go through the same rule on both servers, as files named for their version, so a browser keeps them for a year.
