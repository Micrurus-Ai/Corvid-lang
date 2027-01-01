# A wrong number of values is shown at its call

## Fixed

- **A call given no values where it needs some is underlined itself.** `twice()` was underlined at the first line of the file, `Point()` at the type's declaration, and a type or a function from another file at a line that had nothing to do with it.
