### A tool and an approval take a grounded number in native code (grounded methods GM-4c-3)

The last slice of the [GM-4c design](../docs/proposals/grounded-numbers-in-native-code.md#gm-4c-in-detail-designed-2026-12-05): the places that were handed a grounded number and read a plain one.

**A tool parameter declared `Grounded<Int>`.** The design said the tool would be shown the number, as a prompt is. Reading the interpreter showed otherwise: a tool whose parameter is declared grounded is given the value's JSON form, `{"value", "sources"}`, and only an argument passed where a plain type is declared is shown bare. Native code now does the same. It needed no new lowering: GM-4c-2 taught the encoder to write a grounded value, and a tool's arguments are encoded only, so the rule for which tool calls are native now asks the encode question for parameters. A grounded number's refinement is checked on the number.

**An `approve` argument.** An approval is shown a grounded number as its number, read from the heap value without taking a reference, because an approval borrows its arguments.

**A `match` on a grounded number stays refused, for a different reason than the design assumed.** Native code compiles a `match` on an option, a result or a record, and not on any plain number. So there is nothing to read the grounded number into yet. The roadmap item says so.

**A parameter of an exported function stays refused by design:** a host has no sources to give.

**Proof:**
- A library calls a host-registered tool with the first of two grounded numbers. The tool answers 1 only if it received `{"value": 7}` with exactly one source, `count_a`; the host gets `(1, ["seen"])`.
- The storage test's program now makes an approval with a grounded total and still prints 148, with the collector at every allocation and every allocation released.
