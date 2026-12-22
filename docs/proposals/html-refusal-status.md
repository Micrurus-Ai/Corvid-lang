# Return a refusal page with its HTTP status

**Built 2026-12-21**, all three delivery steps, on `corvid serve` and in a built server ([dev-log](../../dev-log/2026-12-21-an-html-route-refuses-with-its-status.md)). The errors are E0740 (a number outside 400 to 499), E0741 (outside a route that answers `html`), E0742 (a page that is not a `String`) and E0064 (no page). Since 2026-12-22, a `std:ui` `redirect_page` called straight after the status is E0743 ([dev-log](../../dev-log/2026-12-22-a-refusal-page-that-moves-on-is-refused-at-check.md)); a page that moves on and is built another way is still refused by the servers when it is sent. What a route's `-> json Result<T, E>` answers for `Err` is not decided here: it is market readiness item 250.

The rest of this page is the proposal as it was accepted.

## Current behavior

A booking handler can tell a visitor that a date is full. A client reading the HTTP status still sees success. A local request for a page containing “Booking unavailable” returned 200 and HTML.

The [route grammar](../reference/grammar.md) gives an HTML handler a string result. The [interpreter's reply code](../../crates/corvid-cli/src/serve_cmd/reply.rs) serves that string as a page. It can turn a move to another page into a 303 redirect. Input checks and access rules can also refuse a request before the handler runs. None lets the handler choose a refusal status for its own page. The [native runner](../../crates/corvid-runtime/src/ffi_bridge/route_runner_exports.rs) likewise receives the text and a page flag with no status selected by the author.

## Decision

Allow a status on the return that supplies the page. A well-formed request that the application cannot accept can then say why.

```corvid-planned
traces: none

type Booking:
    seats: Int

server tickets:
    route POST "/book" form Booking -> html:
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Seats available</h1>"
```

The proposed form is `return status <integer literal> <page expression>`. Read `status` specially only immediately after `return` and before an integer literal. Existing code such as `return status` or `return status(booking)` keeps its meaning. The page expression must produce the same string as an ordinary HTML return. Evaluate it exactly once.

Accept 400 through 499 in HTML route handlers only. These describe a request the application refuses. For a wrong number, say “Use a status from 400 to 499 to refuse this request, or return the page without a status.” For a non-HTML handler, point to the return and say “Only a route that returns HTML can send a refusal page.” No new support for arbitrary headers, redirects, server errors or JSON responses.

An ordinary page keeps its current behavior. A refusal must never turn into a redirect. Reject a refusal page that also asks the browser to move on, before emitting any page or Location header. Preserve the existing checks on identity, permissions, input and rendering errors. Record the actual HTTP outcome. Returning a page does not undo a write, so check the request before changing a booking.

## Alternatives

* A fixed status on the route would also mark successful bookings as refused.
* A special HTML tag would let text in a page influence the response and make the contract hard to inspect.
* A general response object would require a new type and conversion for a single number. Keep the decision visible beside the page being returned.

## Delivery

1. Share the grammar for review for at least one working day. Then update the grammar reference and its checks, parser, formatter and checker together. Test the existing name `status`, missing page, invalid numbers, wrong return type and use outside an HTML handler.
2. Carry the status with the evaluated return value through the shared intermediate representation. A runtime helper should decide the final page status and check for conflicting redirects. Use it in the interpreter and the native server. Extend the runner's answer envelope with a typed HTML body and status. Keep status out of page text and process-wide state. Preserve the decision across an approval pause.
3. Run this same program under both servers in one test. Submit four seats and five seats. Compare 200 and 422 respectively, HTML media type, page content and absence of Location. Alternate and overlap requests to detect leaked status. Cover existing redirects, invalid form input, refusal after approval and a rendered page with the application's own look. Document the behavior only once both servers pass.

This changes no accepted spelling under [the stability policy](../stability.md). The implementation must keep existing return forms working.
