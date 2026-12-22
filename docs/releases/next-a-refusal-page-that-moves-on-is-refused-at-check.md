# A refusal page that moves the browser on is refused at check

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A route that answers `html` and returns `ui.redirect_page(...)` straight after a refusal status no longer compiles:

```corvid
import "std:ui" as ui

type Booking:
    seats: Int

traces: none

server tickets:
    route POST "/book" form Booking -> html:
        return status 409 ui.redirect_page("en", "Booked", "/book")
```

It is error E0744: "this page refuses the request with status 409 and also moves the browser on with `ui.redirect_page`; a refusal page stays where it is". Before, it compiled, and `corvid serve` and a built server both refused to send the page when the route ran, answering `500` with the same reason. The import can be called anything, and `import "std:ui" use redirect_page` is held the same way.

A page that moves on and reaches the status some other way, such as one kept in a name first, is still refused by both servers when it is sent, as before.

## Who is affected

A program with this line never sent its page: every request that reached it was answered `500`. Under [what may change, and how you will be told](../stability.md), a new refusal of something that was a mistake all along is a fix, not a breaking change, and it is listed here.

## What to do

Return the refusal without the move, `return status 409 "<h1>Already booked</h1>"`, or the move without a status, `return ui.redirect_page("en", "Booked", "/book")`.
