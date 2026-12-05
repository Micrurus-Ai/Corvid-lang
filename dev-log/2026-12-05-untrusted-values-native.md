### Native code treats an untrusted value as its plain type (tainted methods TM-2)

`Tainted<T>` is a compile-time mark. At run time the value is a `T`, and the checker has already enforced what untrusted content may not reach. Native lowering did not know that: it chose how to lower an operator or a method by matching operand types, and those matches did not include the mark.

**What that cost, measured or read from the code:**
- **A comparison of untrusted text compared addresses.** `page == "hello"` on a `Tainted<String>` matched none of the text arms and fell through to the integer path, which compared the two pointers. It answered `false` for equal text, silently.
- **`+` on untrusted text was refused by name**, so a program that joined untrusted text ran on the interpreter only.
- **A method on an untrusted value** could not be written at all before TM-1.

**The fix:** one function, `untainted_operation`, gives an operator or a built-in method the same expression with the mark taken off its type and its operands' types. The lowering lowers that, and the native-ability scan judges that, so the two agree. Nothing is unwrapped, because there is nothing to unwrap.

**One companion change in the ownership analysis:** it decides whether `==` borrows its operands (a record or a list) or consumes them (text) by the operand's type. It now asks about the plain type, as the lowering lowers it, so an untrusted record compared with `==` is counted the way it is lowered.

**This depends on** the shared reference-counted rule merged earlier the same day: before it, the analysis did not count an untrusted text as a heap value at all.

**Proof:** a native binary holds untrusted text under two names, trims and upper-cases it, joins it with `+`, compares the result and the original, and measures it. It prints 6, with the collector at every allocation and every allocation released. Before this change the same program was refused at `+`; with `+` removed it compared addresses.
