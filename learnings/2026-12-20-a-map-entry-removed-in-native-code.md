# A map entry removed in a built program

`m.remove(key)` runs in a program built with `corvid build`, as on the interpreter. It answers the removed value, or nothing when the key is not there, and the entries left keep the order they were set in:

```corvid
seen = {"a": 1, "b": 2, "c": 3}
taken = seen.remove("b")   # Some(2)
# seen.keys() is ["a", "c"]
```

The map is changed where it is, so another name for it sees the entry gone.
