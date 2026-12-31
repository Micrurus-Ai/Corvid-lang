# A field is read after the right side of its compound assignment

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`bill.amount += bump(bill)` gives a built program the interpreter's answer.** When the right side changed the same record, a built program read the field before it and lost the change: 11 where `corvid run` gives 21.
