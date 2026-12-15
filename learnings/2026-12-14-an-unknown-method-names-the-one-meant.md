# 2026-12-14: a method from another language is pointed at Corvid's

If you call a method by the name another language uses, the error now names the Corvid method:

```text
error[E0240]: `List<Card>` has no method `len`
  help: did you mean `length`?
```

It knows the common names from Python, JavaScript and Rust (`len`, `count`, `push`, `includes`, `toUpperCase`, `strip`, `reduce`, `unwrap` and others), a name that begins exactly one method (`starts` for `starts_with`), and misspellings as before. A misspelled method of your own type, added with `extend`, is now suggested too.

The other names are not accepted, only pointed at: `length` is still the one way to write it.
