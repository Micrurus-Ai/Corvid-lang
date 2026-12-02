### A typo in a prompt placeholder is a compile error (PT-1)

A brace that names no parameter is text in a prompt template, so `{artcle}` beside a parameter `article` was sent to the model as those characters, and the program answered badly with nothing to say why. Now a brace that is a near miss of a parameter's name is `E0262`, naming the parameter meant:

```text
error[E0262]: prompt `summarize` has no parameter `artcle`; did you mean `article`?
```

**The rule** ([proposal](../docs/proposals/prompt-placeholder-typos.md), by the Windows backend session; agreed by frontend 2026-12-02): the brace's contents, trimmed, are name-shaped and differ from a parameter's name only in letter case, or by at most two edits (one for a name of three characters or fewer). It applies to the single template and every role block. JSON examples and words far from every parameter stay text, so no new syntax is needed. `corvid_ast::prompt_template::near_miss_placeholders` is the one reading, which the checker calls and the browser editor can call.

**Found and strengthened:** method, generic-type and time-zone suggestions each kept their own Levenshtein distance, and none counted a swap of two adjacent letters as one slip. `corvid_ast::spelling::edit_distance` is now the one measure, and all four callers use it.

**Proof:**
- `crates/corvid-driver/tests/prompt_placeholder_typos.rs`: the single template, role blocks, and JSON with a far word compiling;
- `prompt_template` unit tests: each kind of edit, letter case, short names, the closest parameter, and a brace interrupted by a placeholder;
- `spelling` unit tests;
- every `.cor` file in the repository still checks without `E0262`.
