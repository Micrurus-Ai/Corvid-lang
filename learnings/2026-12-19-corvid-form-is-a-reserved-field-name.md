# `corvid_form` is a reserved field name

2026-12-19

A form's input may not have a field named `corvid_form`, as it may not have one named `corvid_csrf`. That goes for an action's input, a field of its one input record, and the record a route reads with `form`.

```corvid
type Tagged:
    corvid_form: String

action tag(t: Tagged) -> String requires anyone:
    return t.corvid_form
```

This is error `E0716`:

> action `tag` has an input named `corvid_form`, the field a form for an action carries its own number in

For a route's form record the message is "field `corvid_form` is reserved: a form carries its own number under that name; rename the field".

A program that used the name stops compiling. Rename the field. A record read as JSON (`body Tagged`) is not a form and is unaffected.

## What the name is for

The compiler now gives every `form_for` call a number and keeps, for each, what it posts to and the words on its button, when those words are written as text in the source:

```corvid
form_for(place_hold, "Hold this book")        # form 1: place_hold, "Hold this book"
form_for("POST /books", "Add book")           # form 2: POST /books, "Add book"
```

`corvid_form` is the field a form says its number in. When `corvid serve` refuses a posted form and draws it again, it reads that number, finds the form among the program's own, checks that the form posts to the address the request came to, and writes that form's words on the button. Nothing the request carried is ever written there: a number that is missing, is not a number, names no form or names a form for another address leaves the button as it was.

## What does not work yet

A form drawn by `form_for` does not send its number yet, so a person who gets a refused form back still sees "Place hold" where the page said "Hold this book", and "Send" on a route's form. Native code draws the same form, and the two must write the field in the same change. A built server does not read the number either. Both are the next slice of [a refused form keeps its button's words](../docs/proposals/a-refused-form-keeps-its-buttons-words.md).

A label that is worked out as the program runs, such as `form_for(place_hold, words)`, has no words the compiler can keep, and will go on saying the action's name.
