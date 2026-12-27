# A built server serves a project's assets and the page script as `corvid serve` does

**Status:** built, for readiness items 406 and 408.

## What is wrong

`corvid serve` answers three kinds of file a built server does not:

- **The project's public assets.** Every file in a project's `assets/` folder is served at `/assets/<name>`. This applies when the program's entry is `src/main.cor` (`serve_cmd.rs`, with the list from `web_assets::list`). A built server serves none of them.
- **The page script.** `/.well-known/corvid/stream.js`, which `std/ui.cor` links, is two JavaScript files (`stream_renderer.js` and `stream.js`) that `corvid serve` includes from its own source. A built server does not serve it, so a `std:ui` page that streams loses its script.
- **Cache headers.** Every file `corvid serve` serves through `browser_asset` carries an `ETag`, answers `If-None-Match` with `304`, and sends `Cache-Control`. That is `no-cache`, or `public, max-age=31536000, immutable` for a versioned compiled script asked for at its own version. A built server sends a file with no `ETag` and mostly no `Cache-Control`.

The same program therefore draws a different page from the two servers, and every page load on a built server fetches every file again.

## The design

1. **One copy of each rule, in the runtime, where both servers read it.**
   - `web_assets::list` (which files are public assets and their media types) moves to `corvid_runtime::web_assets`.
   - The page script's two files move to `corvid-runtime`, served as one constant, `corvid_runtime::page_stream::SCRIPT`, with its path `STREAM_SCRIPT_PATH`.
   - `browser_asset`'s caching rule becomes a pure function, `corvid_runtime::asset_cache::answer(digest, versioned, query, if_none_match) -> AssetAnswer`. It returns the status, the `ETag` and the `Cache-Control`. `corvid serve`'s `browser_asset` calls it, and so does the built server's generated code, which renders it as it already renders `ROUTE_PATH_SOURCE`.
   - `corvid serve`'s answers do not change; its own test of the cache rule holds that.
2. **The build places the assets.** `corvid build --target=server` lists the project's assets with the same function, copies each beside the server's source, and embeds it with `include_bytes!`, as it embeds a project's compiled scripts. A route the program declares at `/assets/<name>` is refused with `corvid serve`'s words.
3. **Every fixed file a built server sends goes through the rule** that `corvid serve` already applies to it: the assets and the favicon unversioned, and the look, the icon and the compiled scripts as versioned files. The page script is the one exception: `corvid serve` sends it plainly, and so does a built server.

## Alternatives

- **Copy the rule into the built server's template.** Rejected under single source of truth: the copies would drift, as the media-type map did before.
- **Read assets from disk when the built server starts.** The build already makes the server one self-contained folder, and `corvid serve` reads them once at start. Embedding gives the same files with nothing to lose at deploy. Rejected.

## The three tiers

- **Interface:** a page's images, fonts and streaming script reach the browser from either server, and are cached alike.
- **Backend:** nothing new. The files are fixed at build time.
- **AI:** an assistant reads typed actions, not files, so nothing changes for it.

## Interpreter and native code

One test runs both servers on a project with an `assets/notice.txt`. It asks each for the asset, the asset again with the `ETag` it was given, `/.well-known/corvid/stream.js`, the look and the favicon. It compares the status, `Content-Type`, `ETag`, `Cache-Control` and body.

## Slices

1. Move the three rules into the runtime, with `corvid serve` calling them and its answers unchanged. This touches `serve_cmd.rs`, `serve_cmd/browser_asset.rs`, `web_assets.rs` and `build_cmd/web.rs`, all in Desktop's area, so they are told before the move.
2. The built server serves the assets and the page script through the rule. Held by the test above.
