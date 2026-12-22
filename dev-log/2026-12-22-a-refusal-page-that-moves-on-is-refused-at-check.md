# A refusal page that moves the browser on is refused at check

Market readiness item 251, found with 98. `return status 409 ui.redirect_page("en", "Booked", "/book")` compiled, and both servers refused to send it, answering `500` with the reason. The compiler can see the common shape, so it now refuses it.

**What.**

- **Checker** (`checker/refusal_return.rs`). After the page is checked, a page that is a call the checker resolved to `std:ui`'s `redirect_page` is E0743 when the status is a refusal (400 to 499): "this page refuses the request with status 409 and also moves the browser on with `ui.redirect_page`; a refusal page stays where it is". The help line is the runtime's advice, "return the refusal without the move, or the move without a status", with both shapes. The words follow the servers' reason (`corvid_runtime::page_answer`), so a reader meets the same sentence at check and at run.
- **Found by what it calls.** The call is read from the target the checker already recorded for the callee (`imported_calls`), not from its text. `import "std:ui" as screens` with `screens.redirect_page(...)`, and `import "std:ui" use redirect_page` with `redirect_page(...)`, are refused alike; a `calc redirect_page` of the program's own is not. The test that a module is `std:ui` is now one function, `import_call::is_std_ui`, which the bound-control check also calls; it was written inline there before.
- **Status outside 400 to 499.** `return status 303 ui.redirect_page(...)` stays E0740 alone, which already says to return the page without a status. No status is allowed with a redirect page: the servers refuse every refusal status with a page that moves on, and the checker allows no other status.
- **The servers' check stays** for a page that moves on and reaches the status another way. `an_html_route_refuses_with_its_status_on_both_servers` now keeps the page in a name first (`moved = ui.redirect_page(...)` then `return status 409 moved`), so it still holds the `500` on both servers.
- **Error reference** regenerated with `CORVID_UPDATE_SNAPSHOTS=1`.

**Three tiers.** The backend's rule reaches the author before deployment, where a person filling the form would otherwise have seen a `500`. An assistant calling the route meets the same refusal the person would, since nothing about the route's answer changed.

**Not chosen.** Matching the text `ui.redirect_page` would miss another alias and refuse a function of the program's own. Following the page through a name, or through a function of the program's own, needs a flow analysis of where a page came from; the servers' check already holds those, so it is left there.

**Stability.** A program with this line now fails to compile. It never sent its page: every request that reached the line was answered `500`. Under the stability page's "New refusals", that is a fix, recorded in `docs/releases/next-a-refusal-page-that-moves-on-is-refused-at-check.md`.

**Tested.** See the pull request.
