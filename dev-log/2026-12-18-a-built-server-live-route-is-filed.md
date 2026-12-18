# A built server's `live` route, filed

While building undo for a built server, I checked whether a live page
updates after a built server's commit. It cannot. `corvid build
--target=server` refuses a `live` route by name ("runs under `corvid
serve` only for now"). That is a correct narrowing: it refuses rather
than degrades. But the roadmap did not list it, so nothing scheduled its
widening. It is now on the backend list as #957. It needs a proposal
before it is built, because a route runner serves one request per
process, and a commit there has to reach subscriptions the server holds.

Also corrected: the refused-form proposal still said a built server
answers a refused form with slice 1's page. Since #878, a built server
draws the form again through the same runtime function `corvid serve`
uses.

Tested: the refusal, by building `crates/corvid-cli/tests/fixtures/live_cards.cor`
with `--target=server`. No code changed.
