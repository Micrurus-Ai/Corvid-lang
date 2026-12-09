# An operator's result is grounded only when its operands are sourced

Market readiness, item 8: "Grounded values can be laundered by concatenation."

## The problem

```corvid
effect retrieval:
    data: grounded

tool fetch(id: String) -> Grounded<String> uses retrieval

prompt invent(question: String) -> String:
    """Answer {question}"""

agent answer(id: String) -> Grounded<String>:
    doc = fetch(id)
    return doc + invent(id)
```

This compiles today. `invent` is a model call with no sources, and its text leaves `answer` typed `Grounded<String>`, presented to a person or an assistant as sourced from the document. The same holds for an `Uncertain<String>`, for a request parameter, and for arithmetic: `price * quantity` is a grounded number when only `price` has a source.

The cause is the operator rule of the provenance design (D1, 2026-05-12): an operator with **at least one** grounded operand gives a grounded result. That rule reads `Grounded` as a mark that spreads. But `Grounded<T>` is a claim in the other direction: *this value comes from these sources*. A claim like that holds for a result only when it holds for everything that went into it.

String interpolation already behaves the other way: `"{doc} and {extra}"` is a plain `String`. So the two ways to build text disagree today.

## The rule

**An operator's result is grounded when every operand is grounded or is written in the program as a literal.** Otherwise the result is not grounded.

```corvid
doc + " (from the policy)"      # grounded: the literal is the program's own text
count + 1                       # grounded
score > 0.5                     # grounded
doc + other_doc                 # grounded, when both are
doc + invent(id)                # String: model text with no source
doc + note                      # String: `note` is a parameter with no source
price * quantity                # not grounded, unless `quantity` is
```

It is one rule for every operator the old rule covered: arithmetic, comparison, and joining strings and lists. `and` and `or` are unchanged.

A literal counts because the program's text is the developer's, readable in the source and reviewed with it; the runtime records it in the result's provenance as an operand with no source. What the rule stops is a value from *outside the program text* (a model, a request, a file) entering a grounded value without a source.

Where the result stops being grounded, the grounded operand's sources are dropped at that operand, and the drop is the same visible, recorded step as every other place a grounded value becomes a plain one:

- returning the result from an agent declared `-> Grounded<T>` is an error: the new `E0267`, at the operand with no source, when the operator is what is returned; the ordinary return mismatch `E0207` when the result went through a name first;
- inside an `@grounded_pure` agent the operator itself is refused, as every other dropped source is;
- the lowered program carries the unwrap, so the interpreter and native code give the same plain value. Neither runtime changes.

An `Uncertain<T>` operand with a grounded one now gives an `Uncertain<T>`: it was absorbed into the grounded result before, and its confidence with it.

**Decided by the owner, 2026-12-09: a literal counts.** The alternative, where only grounded operands keep the result grounded, was put to the owner with its cost (`"Found: " + doc`, `count + 1` and `score > 0.5` would stop being grounded) and declined. The claim Corvid makes is therefore: *the compiler refuses to present model output or user input with no source as grounded.* It does not claim that a grounded value holds nothing the developer wrote.

## To keep a result grounded

Give the other operand a source (return it from a tool or prompt that uses a `data: grounded` effect), or keep the grounded value whole and add the surrounding words where it is shown. Nothing new is added to the language for this.

## Why not the alternatives

- **Leave the rule and narrow the README.** The README would have to say a grounded value may contain model text that has no source. That is the property people want `Grounded<T>` for.
- **Make the mixed operator a compile error.** `total = price * quantity` and `"Hello " + name + doc` are ordinary code where the author does not ask for a grounded result. The error belongs where a grounded value is *claimed* (a `-> Grounded<T>` return, an `@grounded_pure` agent), and it is already raised there.
- **No exception for literals.** `count + 1` and `"Source: " + doc` would lose their sources and almost every use of a grounded value would need restructuring. A literal is not an input from outside.
- **Only fix `+` on strings.** The same weakness is in every operator; one rule for all of them is also simpler to state.
- **A marker to keep the result grounded anyway** (`doc.joined_with_unsourced(x)`). A second way to say something false about the result; not added.

## The three tiers

- **Backend:** a `Grounded<T>` returned by an action is now sourced in every operand, so it can be stored and passed on as that.
- **UI:** a screen that shows "from these sources" beside a grounded value is not showing model text under that label. Formatting words belong in the view, where they were always visible as the view's.
- **AI:** an assistant reading typed state gets `Grounded<T>` only for values whose inputs all had sources, and a model's own unsourced text cannot return to it as grounded.

## Scope

One slice: the checker rule in `check_binop`, the `E0209` hint, tests, the invention catalog, the README sentence check, the design note in `docs/meta/grounded-propagation-design.md`.

Not in this slice, filed on the list:

- **Builtin methods.** A method is grounded by its receiver *or any argument* (`text.replace(a, b)`, `parts.join(sep)`). The same rule should hold for arguments that become part of the result, and not for ones that only select (`items.get(i)`). It needs a per-method decision.
- **Names bound to literals** as "written in the program". Only literals (and lists of literals) count today; `head = "Summary: "` then `head + doc` is refused the same as any other name, and the literal must be written in place. Accepting it needs every assignment to the name checked.
