# A rule on an optional field

Readiness item 238. "Optional, and at most 80 characters when given" is one of the commonest fields there is. Until now Corvid refused it:

```text
refinement `len_between(1, 80)` requires a String or List field, but the field is `Option`
```

and the same for a range on an `Option<Int>` or an `Option<Decimal>`. Nothing went unchecked, since it did not compile, but the only way to write the field was a calc of the program's own.

## The design in a program

```corvid
type NewContact:
    name: String where len_between(1, 40)
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    tip: Option<Decimal> where at_most_places(2)

agent greet(nickname: Option<String> where len_between(2, 8)) -> String:
    return match nickname:
        Some(name) -> "hello " + name
        None -> "hello"

table Entry:
    key id: Int numbered
    phone: Option<String> where len_between(3, 15)
```

`where <rule>` on an `Option<T>` means the rule on `T` holds when the value is `Some`. `None` always passes. That is the whole meaning, on a record's field, a parameter and a table's column, on the interpreter and in native code.

## No new syntax

The rule is written as on the type. Other spellings were considered:

- `note: Option<String where len_between(1, 80)>`, the rule inside the type argument. It puts a rule where a type is expected, which no other place in Corvid does, and it reads as a type with a rule rather than a field with one.
- `note: String? where len_between(1, 80)` or `optional note: ...`. A second spelling of `Option`, which the rules forbid ("one obvious way").
- A new rule word, `when_given len_between(1, 80)`. It repeats what the type already says.

The form shipped is the most readable because each part says one thing: the rule describes the value, and the `Option` says it may be absent. A first-time reader of `note: Option<String> where len_between(1, 80)` reads "an optional note of 1 to 80 characters", which is what it means. The compiler knows the field is optional, so the source does not say it twice.

## One place decides what a rule is said of

`corvid_types::Type::ruled` answers which type a rule measures on a slot: on an `Option<T>`, the `T`; on any other type, the type itself. One `Option` is opened, never two, so a rule on `Option<Option<String>>` is still refused. Every check asks it, and each passes `None` without asking the rule, in its own representation of `None`:

- the checker reads the same rule from the written type (`refined_type_name` opens one `Option`, through aliases), so a rule on an `Option` of a type it does not measure is refused naming the `Option`: "but the field is `Option<Float>`";
- the checker's constant check reads `Some("")` as the constant `""`, so `Contact(Some(""))` is a compile error and `Contact(None)` is not;
- the lowering to the program that runs turns a whole range on an `Option<Decimal>` into a range of decimals, as on a `Decimal`;
- the interpreter's one funnel, `refinement_breach_of`, passes `OptionNone` and checks the value inside `OptionSome`, so a record built or updated, a field assigned, a call started and a table row written or read back all hold it;
- native code's `emit_refinement_check` branches on the pointer: an empty pointer passes, and otherwise the value (or for an `Option<Int>` the payload of its box) is checked by the type's own check, with the same sentence;
- the shared decoder's `rule_refuses` passes `null`, and a field left out is `None` before any rule is asked, so a JSON body, a query, a form, an action's input, a model's answer and `from_json` agree on both servers.

The sentence is the type's: a refused `Some("")` is "`` `Contact.note` must be len_between(1, 10), but this value is "" ``" and "Write text of 1 to 10 characters.", showing the value the `Option` holds. The author's own words after `else` (#1093) are said the same way.

## Forms

Until now a form could not draw an optional field at all: `form_for` on a record with one was a compile error ("which a form cannot show yet"). A rule on an optional field is only useful in a form if the form can draw the field, so this slice draws it:

- an `Option` of a type a form draws is that type's control, never `required`;
- its rule is drawn as on the type: `minlength`, `min`, `max` and `pattern`. A browser checks these only on a control that holds something, which is exactly a rule on an `Option`;
- a choice of `Bool` or plain options opens on an empty option that can be chosen;
- the server reads a control left empty as `None`.

**Empty text is `None`.** A browser sends every control it draws, a blank one as empty text, so a person who leaves an optional field blank sends `note=`. Before this slice the server read that as `Some("")` for an `Option<String>` and refused it for an `Option<Int>` as text that is not a number. Neither is what the person meant. Now empty text under an optional field is `None`, as a field left out already was, on `corvid serve`, a built server and `corvid act`, for a form and a query alike (`request_text::field_texts`, the one rule all three read through). This changes what a program is handed for `?note=` on an `Option<String>`, so it has its own heading in the release notes ([`docs/releases/next-an-optional-field-left-empty-is-none.md`](../releases/next-an-optional-field-left-empty-is-none.md)). A program that wanted empty text as a value declares the field `String`, where empty text stays text.

## Schemas and the contract

The rule is published on the inner type, as today's optional fields are published: the field is not in `required`, its type allows `null`, and the bounds sit beside it (`{"type": ["string", "null"], "minLength": 1, "maxLength": 80}`). JSON Schema applies `minLength`, `minimum` and `pattern` only to a value of the kind they measure, so `null` passes, which is the rule's meaning. A whole range on an `Option<Decimal>` is published as decimal bounds, and the length of an `Option<List<T>>` as `minItems` and `maxItems`. The application contract carries the same bounds on the field.

## A calc rule on an `Option`

A calc rule keeps the meaning it has today: it is given the whole value of its slot, an `Option` included, so the calc takes `Option<String>` and says what `None` means. It may refuse `None`, which a built-in rule never does, and that is the reason to keep it: a calc is how an author states a rule the built-in ones cannot. Giving a calc only the `T` would remove that and change what programs written today mean. A calc that takes the `T` of an `Option<T>` field is refused by name, with the fix:

```text
`valid_sku` takes a `String`, and the field is an `Option<String>`: a calc rule is given the whole value, so make `valid_sku` take an `Option<String>` and say what `None` means
```

## Use all three tiers

- **Backend.** The rule holds wherever a value is made or arrives, on both engines, from the one declaration.
- **Interface.** The form draws the optional field, not required, with the rule's `minlength`, `min`, `max` or `pattern`, and a refused value comes back beside its field in the rule's sentence or the author's words.
- **AI.** An assistant's input schema carries the rule on the nullable field, so it knows it may leave the field out and what a value must be; a refused call is told the entry as a tool error it can correct.

## Slices

One slice: the checker, the lowering, the interpreter, native code, the decoder, the request-text rule, forms, the schemas and the contract, with tests that run each case on the interpreter and as a built binary, and on `corvid serve` and a built server.

## Out of scope

- A form for a live page (`browser_fields`) still takes no optional field; it is unchanged.
- A form drawn for an action's own parameters draws no rules for any parameter (filed with item 227's slice); an optional parameter's rule is checked by the server there, as every parameter's is.
