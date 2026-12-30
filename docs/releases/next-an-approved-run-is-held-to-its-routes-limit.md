# An approved run is held to its route's limit

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built server now ends an approved request's run at its route's limit, even when the run does not stop itself.** In a program where any route said `timeout: none`, a run that did not stop at its own limit after a person approved it was never ended, and the approval was never answered. The approval is now answered with the route's late sentence, one second after the limit, as `corvid serve` answers it.

**Who is affected:** a program built with `corvid build --target server` that has an `@approval` route and a `timeout: none` route.

**What to do:** nothing. Build the server again on this release.
