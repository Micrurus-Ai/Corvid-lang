# A page route refuses with its own status

A route that answers `html` can refuse a request it cannot accept and say why on the page, with the status that says it was refused:

```corvid
traces: none

type Booking:
    seats: Int

server tickets:
    route POST "/book" form Booking -> html:
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Seats available</h1>"
```

Four seats are answered `200` with "Seats available". Five are answered `422` with "Choose at most four seats", as a page and with no `Location`, so a browser shows the page and a program that reads the status sees the refusal. Before this, the only way to show the refusal was a page answered `200`.

- The status is a whole number from 400 to 499. Any other is a compile error (E0740): "Use a status from 400 to 499 to refuse this request, or return the page without a status."
- Only a route that answers `html` can send one (E0741). An agent, a `calc` or a `-> json` route cannot.
- The page is the page's text, a `String`, as any return of the route is (E0742), and it is written after the number: `return status 422` alone is E0064.
- `status` is read this way only straight after `return` and before a number. `return status`, `return status(booking)` and `return status + 1` mean what they meant.
- A page drawn with `ui.page` keeps Corvid's look when it refuses.
- A refusal page stays where it is. A page made with `ui.redirect_page` that is also returned with a status is not sent: the server answers `500`, "This page could not be shown", with the reason. A redirect without a status is still `303` and its `Location`.
- Returning a page does not undo what the route already wrote. Check the request first, then change what it changes.
- A route behind `@approval` that refuses once the reviewer approves says so: the approval's answer, and what the person who asked reads at `GET /__approvals/<id>`, carry `result_status: 422` beside the page, and the reviewer's page says "It refused the request with status 422 and this page:".

A route that answers `-> json Result<T, E>` still answers `200` for an `Err`; that is market readiness item 250.

**Where it runs.** On the interpreter (`corvid serve`) and in a built server (`corvid build --target=server`), with the same answer, held by one test that sends the same requests to both.
