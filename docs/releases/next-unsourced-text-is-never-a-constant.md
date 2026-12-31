# Unsourced text is never taken for a constant

## What stopped compiling

A name for text or a list the program writes itself counts as having a source when it stands beside a `Grounded` value. Two mistakes were not seen, and text with no source could be returned as `Grounded`. Both are now refused with E0267:

- taking a record apart into such a name: `Note { text: head } = note`;
- a named list that something else can write into: one with a second name that is written to, passed to an agent, or put in a record.

If your program is refused and the list is never changed, write the list in place, `["bird"] + doc`, or give the other use a list of its own.
