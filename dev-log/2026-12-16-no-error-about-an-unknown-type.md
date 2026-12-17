### No error about an unknown type

**Why.** A tester renamed a table's field in one place and got the right error, "no field named `name`", and then a second: "`<unknown>` has no method `to_string`", whose help talked about `extend` (readiness item 183, first half). `<unknown>` is a type the author never wrote.

**What changed.** A method called on a value whose type is unknown, when an error has already been reported, gets no error of its own; its arguments are still checked. When nothing has been reported yet, the error stands, so an unknown type can never pass in silence.

**Tested.** A new driver test: a method on a missing field reports the field alone; a method that does not exist on a known type is still an error. The type checker's unit tests (598), the driver's unit tests and the test that compiles every docs example (292). Before the change `corvid check` gave both errors. On Linux.

**Not tested.** The rest of the workspace's tests locally; CI runs them.

**Both tiers.** A compiler message, the same for a program run or built.
