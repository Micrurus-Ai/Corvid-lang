# A list reversed in a built program

`xs.reverse()` runs in a program built with `corvid build`, as on the interpreter. The list is reversed where it is, so another name bound to the same list sees the new order:

```corvid
numbers = [1, 2, 3]
same = numbers
numbers.reverse()
# same[0] is 3
```

`sort` runs in a built program too. `remove` on a map still runs on the interpreter only, and a build says so by name.
