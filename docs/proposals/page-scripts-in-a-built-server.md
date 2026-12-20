# A built server's pages carry their scripts, and move the browser on

**Status:** proposed 2026-12-18 by the Mac session. No grammar change. Backend roadmap item "A built server's page gets no scripts and does not move the browser on", brought forward when the starter board was built natively (`crates/corvid-cli/tests/the_starter_board_serves_from_both_servers.rs`).

## The problem

`corvid new board` builds with `corvid build --target=server`, and every answer the built server gives matches `corvid serve`'s but one. A page's scripts are missing in two ways:

- **The script `corvid serve` attaches.** A page with a form to an action, a form region or a form to a changing route gets `action-forms.js` attached at the end of its body (`serve_cmd/browser_asset.rs`, `PageScripts::attach`). That script puts the session's CSRF token in each form. A built server attaches nothing, so a form on the built board goes out with `corvid_csrf=""` and is refused. A person cannot use the built board from its page.
- **The scripts a page links itself.** `std:ui` writes `<script src="/target/wasm/project-board.js">` for card columns and `activity-history.js` for the activity panel. `corvid serve` serves them, along with `events.js` (form controls), `action-progress.js`, `csrf.js` and `live-actions.js`. The generated server has no route for any of them (none of their names appears in `crates/corvid-driver/src/build/`), so on a built server those links find nothing: no drag between columns, and no activity panel.

A page made by `ui.redirect_page` has the same gap. `corvid serve` answers it `303` with `Location` (`serve_cmd/moved_on.rs`), and a built server answers `200` with the document.

## The design

Nothing in a program changes. The board's page, written as today, gets on a built server the scripts and answers it gets under `corvid serve`:

```corvid
server project_board:
    route GET "/" -> html requires permission("board.view"):
        return board_page(actor)
```

- **One copy of the rule, in the runtime.** `corvid_runtime::page_scripts` holds what `PageScripts` holds now: which tag to attach, chosen from the page's marks (`data-corvid-action`, `data-corvid-form-region`, the route form mark, and the quantity and events entry points), and the tag's `integrity` digest. It also takes `moved_on::destination`. `corvid serve`'s `browser_asset.rs` and `moved_on.rs` become calls to it, with no answer changed. The rule is plain text in and text out, so the route runner can call it where it already applies the look (`corvid_route_answered`).
- **One copy of each script, where both servers can read it.** The scripts that do not depend on the program (`action-progress.js`, `project-board.js`, `activity-history.js`, `csrf.js`, the default `events.js`) move from `crates/corvid-cli/src/serve_cmd/` and `sdk/` into the runtime as `include_str!` constants beside the look and the icon. `corvid serve` serves those constants. The generated server embeds them as it embeds the look, at the same addresses, with the same caching headers (`browser_asset` moves with them).
- **`action-forms.js` is made at build time from the contract.** Its first two lines list the program's ordinary actions and its actions with progress. The runtime gains one function that writes the whole script from those two lists, which `corvid serve` calls at start and `corvid build` calls when it renders the server. So both servers send the same bytes and the same digest. The digest is written into the route table, and the runner attaches the tag through the shared rule.
- **A page that moves on.** After the runner attaches scripts and the look, it asks the shared rule for a destination. The server answers `303` with `Location` and the page as body, as `corvid serve` does. Only an address of this application is sent, as now.
- **Compiled event scripts are refused by name.** When a project has `src/events.cor` built to `target/wasm/events.js` and `events.wasm`, `corvid serve` serves those files. This slice builds the default form-controls script only. A built server for a project with compiled event scripts is refused at build, naming the files, until a second slice embeds them. Refusing is better than serving the default script in their place.
- **`live-actions.js` waits for live routes.** It is the client of a `live` route, which a built server refuses today (#957). It stays out of the built server with that refusal.

## Using all three tiers

- **Backend:** the route runner already decides the page's look in the runtime. The scripts and the redirect join it, so the decision is made once for both servers.
- **Interface:** this is what makes a page drawn by `std:ui` work once deployed: forms that carry their token, drag between columns, the activity panel and the redirect after a save. The interface session's scripts are not changed, only moved, and `mini-pc` is told before they move.
- **AI:** an assistant uses actions, not pages, so it is not affected. The activity panel it fills becomes visible on a built server.

## Alternatives considered

- **Attach in the generated server instead of the runner.** The server would need its own copy of the marks rule. Rejected under "Single source of truth".
- **Serve the scripts from the files on disk at run time.** A built server ships as one binary. Reading `crates/` at run time would tie it to a source checkout. Rejected.
- **Serve the default `events.js` for a project with compiled events.** This would quietly replace the program's own handlers. Rejected under "Narrow by refusing, never by degrading".

## Slices

1. Move the rule, the redirect destination and the fixed scripts into the runtime, with `corvid serve` calling them and no answer changed. Its tests stay as they are.
2. The built server: embed the scripts, attach the tag in the runner, write `action-forms.js` at build, answer a page that moves on with `303`, and refuse compiled event scripts by name. Test: the starter-board test compares the pages whole, with no named exception, and fetches each linked script from both servers. A second test drives the built board's form in a browser and sees the card added.
3. Compiled event scripts in a built server.

Progress, 2026-12-18. Slice 2 was built in three parts. The forms script and its two imports came first (`corvid_runtime::page_forms`, with `corvid_driver::forms_script` writing it from the contract). Then the fixed scripts (`corvid_runtime::page_scripts::FIXED_SCRIPTS`, one list both servers serve) and the `303` (`corvid_runtime::moved_on`, applied by the route runner after the look). Then the default `events.js`, attached by `corvid_runtime::page_scripts::attach_events_script`, with a project's own compiled event scripts refused at build by name. Slice 3 remains.

## Out of scope

`live` routes and their client (#957). Changing what any script does.

Progress, 2026-12-20. The second slice is built ([dev-log](../../dev-log/2026-12-20-a-built-server-sends-a-projects-event-scripts.md)). Which of a project's compiled event scripts a server sends is decided once, in `corvid_driver::project_event_scripts`, which `corvid serve` now calls in place of its own copy. A built server copies the same files beside its source and embeds them, and serves each at the address and with the type `corvid serve` uses. Its runner attaches `events.js`, or `events.quantity.js` on a page of quantities, by the rule in `corvid_runtime::page_scripts`, given both tags. A program that answers one of those addresses itself is refused by both servers in the same words. The refusal is retired.

## Stability

Under [what may change, and how you will be told](../stability.md), nothing a program or its data depends on changes. `corvid serve` sends the same bytes at the same addresses. A built server gains answers it did not give before. Nothing it answered before changes, except that a page that moves on becomes `303`, as under `corvid serve`.
