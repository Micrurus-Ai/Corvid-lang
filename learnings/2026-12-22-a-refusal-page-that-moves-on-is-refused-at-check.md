# A refusal page that moves the browser on is refused at check

A refusal page stays where it is. A route that answers `html` and writes a redirect page straight after the status is now a compile error:

```corvid
import "std:ui" as ui

type Booking:
    seats: Int

traces: none

server tickets:
    route POST "/book" form Booking -> html:
        return status 409 ui.redirect_page("en", "Booked", "/book")
```

```text
[E0744] error: this page refuses the request with status 409 and also moves the browser on with `ui.redirect_page`; a refusal page stays where it is
help: return the refusal without the move, or the move without a status: `return status 409 "<h1>...</h1>"` stays, and a page from `redirect_page` returned with no status moves the browser on
```

- The call is found by what it calls, not by how it is spelled: `import "std:ui" as screens` and `screens.redirect_page(...)`, or `import "std:ui" use redirect_page` and `redirect_page(...)`, are refused alike. A function of your own called `redirect_page` is not.
- Only a status from 400 to 499 is read as a refusal. `return status 303 ui.redirect_page(...)` is E0740, which already says to return the page without a status.
- A redirect page that reaches the status some other way, such as `moved = ui.redirect_page(...)` then `return status 409 moved`, still compiles. `corvid serve` and a built server refuse to send it when the route runs, answering `500`, "This page could not be shown", with the same reason.
