# 2026-12-10: parse errors name words as you wrote them

A syntax error now describes what it found the way the source spells it:

```text
found the keyword `agent`, expected a name; `agent` is a word of the language, so choose another
found the end of the line, expected `:` after agent signature
found the name `manager`, expected a comma-separated permission string
```

Before, these said "unexpected token `KwAgent`", "`Newline`" or "`identifier `manager``".

Two more changes you may notice:

- One mistake inside a declaration is one error. The rest of that declaration is skipped by its indentation, and the declarations after it are checked as usual. Before, a mistake could be followed by errors about things that were not wrong.
- A role that does not parse no longer removes its `identity` block. The other roles stay declared.

A word of the language cannot be a name: a role, a field or a parameter called `agent`, `tool`, `type` or `match` needs another name.
