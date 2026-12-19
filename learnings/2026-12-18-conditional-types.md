# Give both sides of a choice the same type

In `1 if ready else "waiting"`, the first result is an integer and the
second is text. Corvid now names the two types and points to the
`if ... else` expression. If this value is a label, write
`"1" if ready else "waiting"` so both sides produce text.
