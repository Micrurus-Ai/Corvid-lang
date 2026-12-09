# 2026-12-09: joining a grounded value with unsourced text is no longer grounded

```corvid
agent answer(id: String) -> Grounded<String>:
    doc = fetch(id)
    return doc + invent(id)
```

`fetch` returns a `Grounded<String>`; `invent` is a prompt with no sources. This used to compile, and the invented text left as grounded. It is now an error at `invent(id)`:

```
E0267: this operand has no source, so the result is not the `Grounded<String>` this returns
```

The rule, for `+ - * / %` and the comparisons: **the result is grounded when every operand is grounded or is a literal written in the program.**

```corvid
"Found: " + doc        # grounded
doc + other_doc        # grounded, when both are
count + 1              # grounded
doc + note             # String: `note` is a parameter
price * quantity       # Int, unless `quantity` is grounded too
```

- Where you do not ask for a grounded result, nothing changes: `price * quantity` returned as an `Int` is ordinary code.
- In an `@grounded_pure` agent the operator itself is refused.
- To keep a result grounded, give the other operand a source, or return the grounded value on its own and add the words in the view.
- `"{doc} and {note}"` was already a plain `String`; `+` now agrees with it.

If your program returned `Grounded<T>` from an operator with a parameter or an unsourced model answer on one side, it stops compiling with `E0267`. That is the change.

Limit today: built-in methods are not held to this rule yet (`doc.replace(a, note)` is still grounded).
