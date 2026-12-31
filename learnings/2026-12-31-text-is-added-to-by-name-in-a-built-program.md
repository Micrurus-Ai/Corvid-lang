# Text is added to by name in a built program

`said += line` adds to a `String` in place, on `corvid run` and in a built program, and so does `note.text += line` on a record's field. A built program does not take it yet on an item of a list of texts, or on an item of a list inside a record: write the whole value back.
