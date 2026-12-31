# A table column of a choice imported from another file is built

A table such as `Book` with `genre: Option<Genre>`, where `Genre` is a `choice` imported from another file, is stored by a built program and a built server. An earlier build refused it, saying the column "holds a `Grounded` value", a word such a program does not contain.
