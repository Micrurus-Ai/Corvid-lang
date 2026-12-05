### Native code runs built-in methods on a grounded number (grounded methods GM-4b)

GM-4a made a native grounded number a heap value with its own sources, and left one use refused by name: a built-in method on one, such as `count.to_string()`. This slice removes that refusal.

**How:** the wrapper GM-2 built for methods on grounded values gathers each grounded operand's sources from its name, then lowers the same call on plain values. For a grounded number operand it now also reads the number out of the heap value, without taking a reference, into a name of its own that only this call sees, and hands the plain call that name. The result carries the sources as before; a number or boolean result becomes a new grounded number.

**Decision: a borrowed read, not `UnwrapGrounded`.** Operators (GM-4a) read a grounded number by wrapping it in `UnwrapGrounded`, which consumes the value. The ownership analysis counts an operator's operands as consumed, so that is right there. It counts a method's operands as borrowed, so the same wrapping would release the value twice. The method wrapper therefore reads the payload and leaves the value for its owner to release. The existing leak-counting tests cover this path.

**The list of handled uses** (`corvid_codegen_cl::grounded_number`) now takes a method with a grounded number operand whenever its result is grounded, which is every such call the checker types.

**Proof:**
- A library computes `first.to_string().length()` on the first of two grounded numbers; the host receives `(1, ["count_a"])`: the right digit count and the first number's own sources.
- The native-ability test that expected a refusal for `n.to_string()` now expects it to be taken.

**Still narrowed:** inside a `match` arm or a lambda body the operand must already be a name, as for every grounded method call (on the roadmap).
