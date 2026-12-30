# A returned refusal uses the form's own label

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A refusal your program returns with `Type.field.check(value)?` names the field as the person's form does.** A form with a field labelled "Book title" said "Title: Write text that is not blank." at its top, because the label was made from the name of the field whose rule was asked. It now says "Book title: ...". For a field with a JSON key, `path` is that key, so the sentence also appears beside its control; it was shown only in the list.

This holds when the record the caller sent has a field of the same name as the one whose rule was asked. Otherwise the answer is as it was.

**For a client that reads the JSON:** `label` and, for a field with `@json(key: ...)`, `path` can differ from before. They are now what a refused input of the same field has.
