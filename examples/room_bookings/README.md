# Room bookings

Book a room for a time. Two people cannot book the same room for the same moment, however each writes the time, and the page lists what is coming up in Berlin time.

```sh
corvid migrate plan
corvid migrate up
corvid serve
```

Open `http://127.0.0.1:8080/`. Write the time with its offset, such as `2030-03-30T09:00:00+02:00`.

It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md), which records what building it found. The time arrives as text and is read with `parse_instant()`, because a form cannot have an `Instant` field yet.
