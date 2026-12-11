### The breadth test's third application: room bookings

**What was built.** `examples/room_bookings`, 58 lines: bookings in a numbered table with an `Instant` column and `unique room, starts`; a page listing what is coming up in Berlin time; a form that books. The gallery test runs it.

**What worked and is worth saying.** A clash is refused when the two times are written with different offsets, because instants compare on the timeline. The local hour is right on the day before the clocks change. The planner added the query's index and the rule's unique index without being asked.

**What it found** ([`docs/launch/breadth-test.md`](../docs/launch/breadth-test.md), findings 10 to 13).
- A form cannot have an `Instant` field, as it cannot have a `Decimal`.
- A write's result passed to another agent forgets what can refuse it, so a `match` needs an arm that cannot run.
- No way to write a time for a person; the fields are padded by hand.
- The time reference says table columns of time types are still to come; they work.

None is fixed here; the breadth test records first.

**Tested.** The gallery test: a booking, a clash written in another offset, a later booking, a past one left off the list, and text that is not a time.

**Not tested.** Sign-in, cancelling, a zone the person chooses, two requests at the same instant.
