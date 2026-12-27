# Function-calling prompts run in built programs

A prompt that lets the model call a program's functions now runs in a program built with `corvid build`, with the same answer, the same conversation and the same refusals as under `corvid run`.

```corvid
type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    return answer_shopper("How many blue and red mugs are there?", stock_of, (a, b) -> a + b)
```

For now a built program takes a function by its name or as a lambda written in the call. A function held in a variable, and a function-calling prompt inside a durable job, still run on the interpreter only; `corvid build` refuses them and says why.
