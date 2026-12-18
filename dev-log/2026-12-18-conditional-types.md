# Explain the two sides of a choice

The parser turns a conditional into a Boolean match. Mark its origin
there, since a developer can also write that same match directly.
Checking keeps one set of rules for what types can join. When joining
fails, the origin selects a message that names both sides in source
order and a hint to give them the same type. The diagnostic keeps its
existing code. Previously saved matches default to an ordinary match.

The regression failed on the old wording. It now covers a single
choice, a chained choice and a written Boolean match. No lowering or
execution rule changes.
