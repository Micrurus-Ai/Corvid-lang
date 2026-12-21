# A rule on an optional field

Every built-in rule goes on an `Option` of the type it goes on, written the same way:

```corvid
type NewContact:
    name: String where len_between(1, 40)
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    tip: Option<Decimal> where between(0, 100) and at_most_places(2)
```

The rule holds the value when there is one, and `None` always passes: `note` may be left out, and when it is given it has 1 to 80 characters. `Some("")` is refused with the rule's own sentence, "Write text of 1 to 80 characters.", or with your words after `else`. It goes on a record's field, a parameter and a table's column. A constant `Some("")` in the source is a compile error; `None` is not.

**Forms draw optional fields.** Before, `form_for` refused a record with an `Option` field. Now an `Option` of a type a form draws is that type's control without `required`, with the rule's `minlength`, `min`, `max` or `pattern`, which a browser checks only when the field holds something. A choice of options gets an empty option that can be chosen. A refused value comes back beside its field in the rule's sentence.

**Empty text is `None`.** A browser sends a blank field as empty text, so a form or a query that sends `note=` under an optional field now hands the program `None`, as a field left out does. Before, an `Option<String>` got `Some("")` and an `Option<Int>` was refused. A JSON body is unchanged: `null` and a field left out are `None`, `""` is text. A program that needs empty text as a value declares the field `String`.

**A schema** publishes the field as one that may be `null` or left out, with the rule's bounds beside it, so an assistant knows it may leave the field out and what a value must be.

**A calc of your own** is given the whole value, the `Option` included, so it takes `Option<String>` and says what `None` means; it may refuse `None`. A calc that takes a `String` on an `Option<String>` field is a compile error that says so. One `Option` is opened, never two: a rule on `Option<Option<String>>` is a compile error.

**Where it runs.** On the interpreter (`corvid run`, `corvid serve`, `corvid test`) and in a native build (`corvid build`, and a built server): the same program gives the same answer, and a value that breaks the rule stops both with the same sentence, whether it was built in code, assigned to a field, passed to a ruled parameter, written to a table, or read with `from_json`.
