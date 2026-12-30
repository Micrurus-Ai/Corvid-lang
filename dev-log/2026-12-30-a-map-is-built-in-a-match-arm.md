# A map is built in a match arm

Readiness 780, the first half. Native code refused a `match` arm, a guard or a branch of `a if condition else b` that built a map, while the interpreter ran it.

## What changed

`result_match::operand_supported` takes a map literal when it takes each of its keys and values, as it already took a list literal when it took each item. A map literal's lowering takes and releases its keys and values as any expression does, so an arm's own reads, which take a reference of their own, are given back.

The words for a method and for a map in the refusal were removed: neither can be the reason an arm is refused now, since whatever in them native code does not run is named first.

## Why a function written in place is still refused

Native code runs a function written in place by lifting it into a function of its own before lowering. Lifting does not reach into a `match` arm, so an arm's lambda arrives at lowering unlifted. Taking it means lifting into arms, a change of its own; 780 stays open for it.

## Tested

On macOS:
- A new parity test builds maps in arms and in both branches, of names the arm reads and text it makes, and reads them with `keys`, `length` and `contains_key`. It compares the interpreter's answer with a built binary's and counts allocations. It fails before the change.
- The refusal's words test, and the driver's test of the refusal that names an arm, now provoke the refusal with a function written in place, and hold its words.
- The whole native code generation suite and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs.
