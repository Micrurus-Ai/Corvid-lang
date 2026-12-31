# A number too large is told its field's own range

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A whole number too large for an `Int` is told the range of its field.** For `seats: Int where between(1, 6)`, someone who sent `12345678901234567890123` was told to write a number between -9223372036854775808 and 9223372036854775807, most of which the field refuses. The sentence is now "Write a number between 1 and 6.", or your own words after `else`. Only the sentence changed: `rule`, `expected` and the status are as they were.
