# A grounded number read from a grounded record's field keeps both sets of sources in a built program

A record can hold a grounded number:

```corvid-fragment
type Tally:
    label: String
    seen: Grounded<Int>
```

When the record itself is grounded, for example `tallies[pick]` where `pick` is a grounded number, `tallies[pick].seen` carries where `seen` came from and where the record came from. The field's own sources come first, then the record's, and its confidence is the lower of the two. This was already true under `corvid run` and `corvid serve`. A built program (`corvid build`) now does the same; before, the build refused it.

A field that holds grounded numbers inside a list or an `Option` (`seen: List<Grounded<Int>>`), read from a grounded record, is still refused by a built program, by name. It runs under `corvid run`.
