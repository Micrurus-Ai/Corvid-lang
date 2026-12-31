# A time in a map is added to in place

## Fixed

- **`spent["ana"] += lap` is accepted where the map holds a `Duration`, an `Instant` or a `ZonedTime`,** with each operator the type has, as it is on a name, a record's field and a list's item. It was refused with "expected a compound operator a `Duration` has".
