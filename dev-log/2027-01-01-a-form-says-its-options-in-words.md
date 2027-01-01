# A form says its options in words

Two AI testers of the fourth round found their options shown as the program names them: a print shop's customer was offered `BusinessCards`. A field's label is made from its name, and an option's was not.

**Decided.** The same function makes both (`readable_label`), so there is nothing to learn or write. The option's name is what is sent, in `value`. `true` and `false` stay as they are, and where two options would read the same, each is shown by its name.

**Left** (readiness 1243): an option cannot be given other words, such as "10:00" for `Ten`; that is `shown as` on an option, a change of the language. The sentence that refuses a choice lists names, since a program that reads it must send one; and the React starter's form shows names.

**Tested.** On Linux: the form's own tests, with an option chosen and with none, and two that would read the same; forms on both engines and blank forms; the book's examples. **Not tested:** a browser.
