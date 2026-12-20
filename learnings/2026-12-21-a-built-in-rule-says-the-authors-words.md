# A built-in rule says your own words

`else` and a text may now follow any built-in rule, as they already followed a rule of your own:

```corvid
type NewOrder:
    quantity: Int where between(1, 99) else "Order between 1 and 99"
    name: String where len_between(1, 40) and not_blank else "Give your name"
    total: Decimal where between(0.01, 1000) and at_most_places(2) else "Write a total up to 1000, to the cent"
```

A person whose `quantity` is refused is told "Order between 1 and 99" in place of "Write a number between 1 and 99.": under the field of a form sent back and in the list at the top of it, as the entry's `message` in a refused request, in `detail`, and in a refused `from_json`. A model whose answer is refused is told the same words. A value your own code builds stops the run, on `corvid run` and in a built program alike, with

```
`NewOrder.quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses)
```

The words change only what is said. The rule accepts and refuses the same values, a refused entry's `rule` still names it, and a published schema keeps `minimum`, `pattern` and the other keys a validator reads, with your words as the field's description. The application contract carries them as `rule_message`.

An empty text, or one of only spaces, is a compile error: write the words, or leave out `else` and the rule's own sentence is told. `else` after `not_blank`, which was refused before, is accepted now.
