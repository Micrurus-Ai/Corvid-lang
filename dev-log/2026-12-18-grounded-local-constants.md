# A local constant keeps the document's sources

A named prefix, a replacement, a method receiver and a list of named
literals all lost grounding on main. The new tests reproduced those
failures. A local is now eligible when it is bound once outside control
flow to something that already counts as written in the program.

The checker sees all writes before deciding about any use. Looking only
at writes so far would let a later change escape the rule. The existing
statement walk sees nested writes, and the same assignment root used
for validation catches updates through an index. The binding itself
is checked in order so an earlier use of a loop variable cannot acquire
sources from a later assignment.

This extends the rule shared by operators and built-in methods. It keeps
both execution tiers on the same decision without adding a native path.
The book gives two examples.

The same report ran on the interpreter and as a built binary. Its JSON
matched after removing read times. The named prefix had the inline
prefix's derived source, and the edited and filled text each named the
retrieval. Tests also cover a later write, a branch, a loop variable,
a compound write, a list update and an unsourced parameter. The retrieval
used a mock model. No hosted model was called.

The workspace check, 637 type-checker tests, 287 driver unit tests and
819 driver integration tests passed. The book check caught a fragment
where it expected a complete program, so the example now gives two agents.
The connector tests passed after excluding their local mock hosts from
the proxy. Only the deliberate corpus fixture disagreed.
