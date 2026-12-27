# A refused Float conversion names its call

When `to_int_truncated()`, `floor()`, `ceil()` or `round()` is given a `Float` that cannot become an `Int`, the run stops with the call and the value first:

```
`1.0e300.round()`: a Float outside the Int range, or not a finite number, cannot become an Int
```

It is the same on `corvid run` and in a program built with `corvid build`, and a library gives its host the same words.
