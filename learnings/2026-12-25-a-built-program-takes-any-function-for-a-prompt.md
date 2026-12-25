# A built program takes a function held in a variable for a prompt

A prompt that lets the model call functions now takes, in a built program, a function held in a variable, as `corvid run` always has. The model is told each function's parameters by the names the function itself has.

```corvid
agent main() -> String:
    find = stock_of
    sum: (Int, Int) -> Int = (x, y) -> x + y
    return answer_shopper("How many blue and red mugs are there?", find, sum)
```

Here the model is told `look_up` takes `sku` and `add` takes `x` and `y`.
