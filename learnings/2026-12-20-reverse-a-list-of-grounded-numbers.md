# Reversing a list of grounded numbers in a built program

A program built with `corvid build` can reverse a list of grounded numbers in place. Each number keeps its sources as it moves:

```corvid
effect retrieval:
    data: grounded

tool lookup(name: String) -> Grounded<String> uses retrieval

agent main() -> Grounded<Int>:
    counts = [lookup("red").length(), lookup("blue").length()]
    counts.reverse()
    return counts[0]
```
