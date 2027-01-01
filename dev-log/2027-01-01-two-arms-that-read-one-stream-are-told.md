# Two arms that read one stream are told

A stream gives each item once. Two arms of a `parallel:` block that read one share its items, in an order timing decides, so an answer, a test or a replay may differ from run to run. Both engines keep it safe (#1750), and the compiler said nothing (readiness 1209).

**Decided.** A warning that names the two arms (`W0903`), told once for each stream, where it is read the second time. Not an error: arms that share the work are a fair use. It follows a stream by its name, by another name given to it, and by a record's field, until the name or the field is given something else.

**Left out on purpose:** a `parallel for` whose body reads one stream. There the sharing is the usual reason to write it. **Still to come** (readiness 1223): a stream inside a whole record or list handed to an arm.

**Tested.** On Linux: two and three arms, a stream in a nested call, by a second name and from a field, names given a stream of their own since, arms with a stream each, a list for both, which is what the warning says to do, the checker's own tests, the error reference and the book's examples. **Not tested:** how an editor draws it.
