# A rule of your own on a number with a point, or on a yes-or-no, builds

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid build` failed on a program with a calc rule on a `Float` or `Bool` field**, such as `share: Float where fraction`, with an internal compiler error. `corvid run` ran it. The built program now runs the rule as `corvid run` does: a value the rule accepts is built, and one it refuses stops with the same sentence, for example:

```text
`Reading.share` must satisfy `fraction`, and this value does not: 1.5
```

**What to do:** nothing.
