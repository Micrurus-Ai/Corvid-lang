# Grounded numbers that keep their sources in native code

Status: proposed 2026-12-04, backend and AI session; GM-4a and GM-4b built 2026-12-05. No new syntax and no change on the interpreter, so nothing for the frontend parser. Roadmap: grounded methods GM-4.

## The problem

In native code a `Grounded<String>` or a grounded record is a heap value, and its sources are kept in an attestation keyed by its pointer. A `Grounded<Int>`, `Grounded<Bool>` or `Grounded<Float>` is a bare number, and its sources live in one slot per thread: "the most recently made grounded number".

That slot cannot say which number it belongs to. Two things follow.

**A library can hand its host the wrong sources.** The only reader of the slot is an exported function returning a grounded number, which takes whatever is in the slot at that moment:

```corvid
pub extern "c"
agent first_count(a: String, b: String) -> Grounded<Int>:
    first = count_in(a)       # sources: document a
    second = count_in(b)      # sources: document b, now in the slot
    return first              # the host is handed document b's sources
```

The interpreter returns `first` with document a's sources. The native library returns the right number with the wrong sources. A wrong source is worse than a missing one, because the caller has no reason to doubt it.

**Measured 2026-12-05, before any fix.** The first test of GM-4a ran this program as a library, with two tools that each answer their argument:
- **As the code stood, the compiler panicked.** The hook that captures a grounded number's sources (`corvid_grounded_capture_scalar_handle`) was declared to the code generator with no return value, and the generated code read one (`index out of bounds`, `lowering/agent.rs`). So no library could export a grounded number at all, and no test covered it.
- **With that declaration corrected, the host received `(7, ["count_b"])`** for `first_count(7, 30)`: the first number with the second one's sources, as predicted.

The panic was therefore hiding the wrong answer. The declaration fix is not shipped on its own, because it would turn a build failure into a confident wrong answer; it lands with the cell, in GM-4a.

**Arithmetic and methods have nothing to read.** `first + second` should carry both sources (contagion, D1). Natively the result is a bare number and inherits whatever is in the slot. A method on a grounded number, such as `count.to_string()`, is refused natively by name since GM-2 for the same reason.

## The design

**A grounded number is a heap value in native code, like every other grounded value.**

- `Grounded<Int>`, `Grounded<Bool>` and `Grounded<Float>` become a small refcounted cell holding the number. Its sources are an attestation keyed by the cell's pointer, in the same map a grounded string uses, and forgotten when the cell is freed, by the same cleanup hook.
- **Made** where a grounded number is made today: a prompt's or a tool's grounded number result is put in a cell and attested.
- **Read** where the program drops the sources: the checker already records every `Grounded<T>` to `T` coercion, and lowering wraps it in `UnwrapGrounded`, which for a number now reads the cell. A condition on a grounded `Bool` is such a site.
- **Operators** read both cells, compute as today (checked arithmetic unchanged), put the result in a new cell and attach both operands' sources through the gathering hook GM-2 added, receiver first. This is the contagion law, exact, in native code.
- **Methods** need nothing new: with a pointer to read sources from, GM-2's refusal of a grounded number operand is dropped, and the call runs through the same wrapper as a method on a grounded string.
- **At the library boundary** the host is given the number and a handle to that cell's own sources, never a slot's.
- **The slot is removed.** With no reader left, "the most recent scalar" and its exports go, so the wrong answer cannot come back.

The cost is one small allocation per grounded number made or computed. Grounded numbers come from tools and prompts, a network call each, so the allocation is not what a program waits for. Plain numbers are untouched.

## The three tiers

- **Backend:** a library's host and a native binary get the sources the interpreter gives, for every grounded value, numbers included. One representation rule: a grounded value is a heap value with an attestation.
- **Frontend:** no wire change. A grounded number already crosses the wire as `{value, sources}` from the interpreter and `corvid serve`.
- **AI:** a count, a score or a yes/no a model or a retrieval tool produced keeps naming where it came from when a native agent computes with it.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep the slot and refuse only the cases that go wrong | The cases are any program with two grounded numbers alive at once. That is most programs that compute with them, and the refusal would have to prove there is only one. |
| A companion variable per grounded number local, holding its sources | Works for named locals only. An expression's intermediate results, a record field, a list item and a function result each need their own answer, and each would be a new place to get it wrong. |
| A two-word value (number, sources) passed everywhere | Every function signature, record layout, list element and JSON plan that can hold a grounded number changes shape. A cell changes one type's representation and reuses what grounded strings already do. |
| Leave native grounded numbers refused entirely | Removes a capability that exists today (a prompt returning `Grounded<Int>` natively), and the launch claims native binaries for whole agents. |

## Slices

- [x] GM-4a, built 2026-12-05 ([as built](#gm-4a-as-built)). The cell: its layout and type info, made from a prompt's and a tool's grounded number result, read by `UnwrapGrounded`, returned across the library boundary with its own handle. Operators on grounded numbers in the same slice, because the representation changes under them. The slot and its exports are removed. Tests: the library example above gives document a's sources (it fails today), `first + second` gives both in operand order, a grounded `Bool` decides a branch, and a run with the collector at every allocation.
- [x] GM-4b, built 2026-12-05. As built, the operand is read with a borrowed read of its payload and not through `UnwrapGrounded`, which consumes the value while the ownership analysis counts a method's operands as borrowed. Planned as: drop GM-2's refusal of a grounded number operand, with the operand read through `UnwrapGrounded`. Tests: `count.to_string()` natively with its sources read by a host, and the native-ability test updated.
- [ ] GM-4c. Grounded numbers inside other values: a record field, a list item, an `Option`, and the JSON plans that encode them. Until it is built, each is refused by name where it is not already.

## GM-4a as built

- **The value** is the C allocator's `corvid_typeinfo_GroundedNumber`: an 8-byte payload holding the number's bits, with a cleanup that forgets its attestation on final release and on a collector sweep. The runtime makes one in `corvid_grounded_attest_int`, `_float` and `_bool`, and in `corvid_grounded_sources_attach` for a number or boolean.
- **One list of handled uses.** `corvid_codegen_cl::grounded_number::unsupported_grounded_number_use` names the first use of a grounded number that native code does not compile. The native-ability scan and `compile_to_object` both ask it, so a use that is not handled is refused before lowering and can never read a pointer as a number.
- **Operators** bind their operands to names in the expansion pass, as GM-2's methods do. The lowering gathers each grounded operand's sources from its name, then lowers the same operator on plain operands, each grounded number wrapped in `UnwrapGrounded`, and attaches the gathered sources to a new grounded number. `total += n` on a grounded number is rewritten to `total = total + n` first, by the rewrite `Decimal` already uses.
- **Found on the way:** the ownership analysis did not count a grounded record or list as reference-counted, so native code never released one. It counts a grounded value as its plain type now; the new test's leak count is what found it.
- **Removed:** `corvid_grounded_capture_scalar_handle`, the "last scalar" slot and its two functions, and `corvid_grounded_field_of`, whose one-source case now goes through the three gathering hooks directly.
- **Narrowed beyond the plan,** each refused by name and filed on the roadmap: an operator with a grounded number or boolean result on grounded records or lists; a grounded number as a tool parameter, an `approve` argument, a `match` subject or a parameter of an exported function; and, inside a `match` arm or a lambda body, an operator on a grounded value that is not already a name.

## Non-scope

- Any change to the interpreter, which already carries sources with every grounded value.
- `Grounded<Decimal>` and other grounded heap values, which already have a pointer and already work.
