# A list sorted in a built program

`xs.sort()` runs in a program built with `corvid build`, in the same order as on the interpreter. Whole numbers sort by value, decimals by their total order (`-0.0` comes before `0.0`), and text by its bytes, so capitals come before small letters and `"a"` comes before `"ab"`:

```corvid
words = ["b", "B", "ab", "a"]
words.sort()
# ["B", "a", "ab", "b"]
```

Like `reverse`, `sort` changes the list where it is, so another name for the list sees it sorted. `remove` on a map still runs on the interpreter only.
