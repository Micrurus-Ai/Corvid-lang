# A built server serves a project's assets and the page script

Readiness 406 and 408. Proposal: [a built server serves assets like corvid serve](../docs/proposals/a-built-server-serves-assets-like-corvid-serve.md).

## What changed

- Three rules moved from `corvid serve` into `corvid-runtime`, with `corvid serve`'s answers unchanged:
  - `web_assets::list` (which files are public assets, and their media types) and `web_assets::project_root`;
  - the page script, as `page_stream::SCRIPT`, `SCRIPT_PATH` and `SCRIPT_TYPE`;
  - the caching rule, as `asset_cache::answer`. It uses the standard library alone, so the built server carries it as source (`ASSET_CACHE_SOURCE`), as it already carries `route_path.rs`. The digest an `ETag` is made from is `asset_tag::digest`.
- `corvid build --target=server` lists the project's assets with the same function and copies each beside the server's source. The generated server embeds each with `include_bytes!` and answers it through `fixed_file`, which calls `asset_cache::answer`.
- The look, the icon, the forms script, the event scripts, the favicon and the live modules all go through `fixed_file` now, marked versioned or not as `corvid serve` marks them. Before, a built server sent them with no `ETag`. The unused constants and functions that sent them are gone.
- The page script is served plainly, with its media type and no caching headers, as `corvid serve` serves it.
- A route at an asset's address, or at the page script's, is refused at build with `corvid serve`'s words.

Desktop agreed to the moves into the runtime (they touch `serve_cmd.rs`). It asked for three things, all done: the cache rule is transport-neutral, the path-safety checks stay in the moved function with a test, and a test runs both servers.

## Tested

- `a_built_server_serves_assets`:
  - `a_projects_assets_and_the_page_script_are_served_alike_on_both_servers` asks each server for an asset, the same asset again with its `ETag`, the page script, Corvid's look and the favicon. It compares status, media type, `ETag`, `Cache-Control` and body. It failed with the built server's asset list emptied: `corvid serve` answered `200`, the built server did not. It passes with the change.
  - `a_route_at_an_assets_address_is_refused_alike_by_both_servers`.
- `corvid-runtime`'s `asset_cache` and `web_assets` tests, including `the_rule_is_the_standard_librarys_alone`.
- The built-server tests that read the look, icon, forms, event and live scripts.

## Not tested

- A binary asset end to end: the test client reads bodies as text, so the both-servers test uses a `.txt` asset. A `.png` goes through the same route and rule.
- A browser: the answers are compared as HTTP, not drawn.

## Found

- The proposal said `corvid serve` sends the look and its fixed scripts without the caching rule. It does not: `serve_cmd.rs` sends them through `browser_asset` as versioned files. The proposal is corrected, and the test now holds the look and the favicon on both servers.
