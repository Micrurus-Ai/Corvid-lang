# Two arms that read one stream are told

A stream gives each item once. Two arms of a `parallel:` block that read one share its items, in an order timing decides, so an answer, a test or a replay may differ from run to run. Both engines keep it safe (#1750), and the compiler said nothing (readiness 1209).

**Decided.** A warning that names the two arms (`W0903`), told once for each stream, where it is read the second time. Not an error: arms that share the work are a fair use. It looks at what each arm's call is handed by name, which the checker already knows.

**Left out on purpose:** a `parallel for` whose body reads one stream. There the sharing is the usual reason to write it. A stream held in a record's field is not seen either.

**Tested.** On Linux: two and three arms, a stream in a nested call, arms with a stream each, a list for both, which is what the warning says to do, the checker's own tests, the error reference and the book's examples. **Not tested:** how an editor draws it.
