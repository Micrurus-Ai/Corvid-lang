# A name for a literal keeps the same sources

A developer should be able to give a prefix a name without losing the
source of a retrieved document. Today writing `"Summary: " + doc` keeps
the source, but naming that prefix makes the result plain.

Treat a local bound once in the straight-line body of a declaration as
the program's own text if its initializer meets the existing literal
rule, including a list, a unary operation or another such constant.
The local adds no source. A grounded input is still required. Use the
same rule for operators, method receivers and contributing arguments.

Look at the entire body before checking its first expression. A second
write anywhere, even later, inside a branch or loop, through an index
or with a compound assignment, disqualifies the binding throughout.
A binding introduced only inside a branch or loop is not proof of an
unconditional value. Parameters and results from calls do not qualify.
Use resolved bindings so two functions can safely use the same name.
This deliberately avoids reasoning about which path runs.

As in the method rule, the checker decides where sources end before
either execution tier receives the program. Compare the values and
sources in a record on the interpreter and in the built executable.
There is no new runtime representation. The backend can retain evidence
in formatted answers, a page can show it, and an assistant can cite it.
No new permission or action is implied.

Under the [stability promise](../stability.md), report the change to
inferred grounding in release notes. The computed text, syntax, stored
formats and command names stay the same.
