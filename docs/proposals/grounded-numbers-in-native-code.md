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
- [ ] GM-4c. Grounded numbers inside other values, [designed 2026-12-05](#gm-4c-in-detail-designed-2026-12-05) as three slices. Until each is built, its uses are refused by name.
  - [x] GM-4c-1, built 2026-12-05. Storage: a record field, a list item, an `Option` and a `Result` payload. Equality on such a value and assigning into an existing slot are refused by name and filed as a widening.
  - [x] GM-4c-2, built 2026-12-05 for `to_json()` and a printed result. The JSON form of a grounded value in native code, for every grounded type. A prompt or tool argument holding one is filed as a widening.
  - [x] GM-4c-3, built 2026-12-05 for a tool parameter and an `approve` argument. As built, a tool parameter declared grounded is given the JSON form with its sources, which is what the interpreter does, and not the bare number this design said. A `match` subject stays refused: native code compiles no `match` on a number yet.

## GM-4a as built

- **The value** is the C allocator's `corvid_typeinfo_GroundedNumber`: an 8-byte payload holding the number's bits, with a cleanup that forgets its attestation on final release and on a collector sweep. The runtime makes one in `corvid_grounded_attest_int`, `_float` and `_bool`, and in `corvid_grounded_sources_attach` for a number or boolean.
- **One list of handled uses.** `corvid_codegen_cl::grounded_number::unsupported_grounded_number_use` names the first use of a grounded number that native code does not compile. The native-ability scan and `compile_to_object` both ask it, so a use that is not handled is refused before lowering and can never read a pointer as a number.
- **Operators** bind their operands to names in the expansion pass, as GM-2's methods do. The lowering gathers each grounded operand's sources from its name, then lowers the same operator on plain operands, each grounded number wrapped in `UnwrapGrounded`, and attaches the gathered sources to a new grounded number. `total += n` on a grounded number is rewritten to `total = total + n` first, by the rewrite `Decimal` already uses.
- **Found on the way:** the ownership analysis did not count a grounded record or list as reference-counted, so native code never released one. It counts a grounded value as its plain type now; the new test's leak count is what found it.
- **Removed:** `corvid_grounded_capture_scalar_handle`, the "last scalar" slot and its two functions, and `corvid_grounded_field_of`, whose one-source case now goes through the three gathering hooks directly.
- **Narrowed beyond the plan,** each refused by name and filed on the roadmap: an operator with a grounded number or boolean result on grounded records or lists; a grounded number as a tool parameter, an `approve` argument, a `match` subject or a parameter of an exported function; and, inside a `match` arm or a lambda body, an operator on a grounded value that is not already a name.

## GM-4c in detail (designed 2026-12-05)

After GM-4a and GM-4b, a grounded number works natively wherever it stands alone: bound to a name, passed, returned, computed with, or the operand of a method. It is still refused inside another value. Reading the code showed that "inside another value" is three different problems, so GM-4c is three slices.

**What the code showed:**
- **Storage is nearly free.** A grounded number is now an ordinary reference-counted pointer. A record field, a list item and a variant payload are 8-byte slots that already hold such pointers, and their release and tracing are driven by one question, `is_refcounted_type`, which already answers yes. What is missing is the type info a list or record names for the slot, and one layout rule: `Option<Int>` is a wide two-slot value, while `Option<Grounded<Int>>` must be the nullable pointer every other option of a heap value is.
- **JSON is refused for every grounded value, not only numbers.** The native JSON encoder's hook for a grounded value answers "native code keeps no provenance". That was true when it was written. It is not true now: every grounded value is a heap value with its sources keyed by its address. So a native route or binary cannot return a `Grounded<String>` inside a record either. This is a wider gap than GM-4, found here.
- **The remaining consumers each read a plain number**: a tool parameter, an `approve` argument, the subject of a `match`.

### GM-4c-1. Storage

```corvid
type Tally:
    label: String
    seen: Grounded<Int>

counts = [count_in(a), count_in(b)]       # List<Grounded<Int>>
best = counts.first()                     # Option<Grounded<Int>>
tally = Tally("reports", counts[0])
```

- A record field, a variant field, a list item, an `Option` payload and a `Result` payload of a grounded number hold the pointer. The item read out of them is the same heap value, with one more reference, so its sources come with it and nothing is copied.
- `Option<Grounded<Int>>` is the nullable-pointer option. The wide-option rule asks about the plain inner type and must keep asking that.
- `for n in counts` binds each grounded number; `counts[i]`, `tally.seen` and a pattern binding read it.
- Structural equality (`tally == other`) compares the numbers, not the pointers. It is refused by name in this slice unless the equality layout is given a "grounded number" slot kind, which is small and is done here.
- The handled-uses list loses its "inside another value" refusals one by one, each with a test, never as a block.

### GM-4c-2. The JSON form of a grounded value in native code

- The encoder's hook reads a grounded value's sources from its address and writes `{"value": ..., "sources": [...]}`, the form the interpreter and `corvid serve` already write. For a grounded number the value is read from the heap value's payload.
- This applies to every grounded type, so a native binary can print, and a native route can return, a grounded string, record or number, alone or inside a record or list.
- Decoding stays refused: decoding never fabricates provenance, on either tier.
- **The three tiers:** this is the slice with a frontend consequence. A native route's grounded result reaches the UI in the same shape the interpreter sends, so the UI's source display works against a native server with no change. Recorded for the frontend roadmap.

### GM-4c-3. The remaining consumers

- **A tool parameter** is shown the number, as a prompt is: the argument is read from the heap value before it is encoded.
- **An `approve` argument** is shown the number in the approval's recorded arguments.
- **A `match` subject** is read once and matched as its plain type; a binding out of it is grounded by the subject's sources, as on the interpreter (GM-3).
- **A parameter of an exported function stays refused, and that is the design, not a narrowing.** A host calling a library has no sources to give, as the command line has none for an entry agent's grounded parameter.

### Alternatives considered

| Alternative | Why not |
| --- | --- |
| Store the bare number in a record or list and keep its sources in a side table keyed by (container, index) | A second place for sources, with its own lifetime and its own way to go stale when the container changes. The heap value already carries them. |
| Encode a native grounded value as its bare value, without sources | Silently drops what the type promises. The refusal that exists today is better than that. |
| One slice for all three | Each has its own failure mode (a wrong layout, a wrong wire shape, a pointer read as a number). Three slices keep each change small enough to test with the collector at every allocation. |

### Proof to ship with each

- GM-4c-1: a native binary builds a record, a list and an option of grounded numbers, reads them back and computes with them, with the collector at every allocation and the leak count checked; a library returns one read out of a list with its own sources.
- GM-4c-2: the same program printed on both tiers gives the same JSON, sources included; a native route returns it.
- GM-4c-3: a tool receives the number; a `match` on a grounded number takes the right arm natively.

## Non-scope

- Any change to the interpreter, which already carries sources with every grounded value.
- `Grounded<Decimal>` and other grounded heap values, which already have a pointer and already work.
