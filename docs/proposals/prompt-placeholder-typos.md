# A typo in a prompt placeholder is a compile error

Proposed 2026-12-01 by the Windows backend session. **Agreed by frontend development 2026-12-02; PT-1 built 2026-12-02** by the Mac session, with the code `E0262`. Frontend noted that both browser builds use the shared parser and checker, so the editor shows the same diagnostic without a copy of the rule. **It changes what the language accepts, and frontend development parses templates too, so this proposal goes to frontend development first** (AGENTS.md, "Grammar shared with the frontend"). It is built once frontend development has not objected within one working day.

## The problem

Since 2026-12-01 every tier reads a prompt template the same way (`corvid_ast::prompt_template`): `{name}` is a placeholder when `name` is one of the prompt's parameters, and any other brace is text. So a typo is sent to the model as text:

```corvid
prompt summarize(article: String where len_between(1, 4000)) -> String:
    with max_tokens 200
    "Summarize this article in three sentences: {artcle}"
```

The model is asked to summarize the literal characters `{artcle}`. Nothing tells the developer; the program runs and answers badly. This is a mistake the compiler can see and a separate stack would ship.

## The design

A brace whose contents are a near miss of one of the prompt's parameter names is a compile error naming the parameter:

```
error[E0xxx]: prompt `summarize` has no parameter `artcle`; did you mean `article`?
  --> app.cor:3:51
   |
 3 |     "Summarize this article in three sentences: {artcle}"
   |                                                  ^^^^^^^^ a placeholder names a parameter
   = help: write `{article}`, or rename the parameter
```

**Near miss** means the contents, trimmed, look like a name (letters, digits and `_`, not starting with a digit) and either differ from a parameter's name only in letter case, or are at most two edits away from it (an insertion, deletion, substitution or swap of adjacent letters), for names of four or more characters, and one edit for shorter ones.

Everything else stays as it is: a parameter's name in braces is a placeholder, and any other brace is text. So a JSON example (`{"answer": "..."}`), a word in braces far from every parameter (`{placeholder}` in a prompt about templates), and code in the instructions are unaffected.

One reading for every tier: the check is a new function in `corvid_ast::prompt_template` (`near_miss_placeholders(template, params)`), which the checker calls and the editor's diagnostics can call, so the compiler and the editor flag the same braces.

## The three questions

- **Backend:** the checker knows every prompt's parameters and templates. The error lands where the other prompt checks do, before a program can run.
- **Frontend:** the editor highlights the same brace with the same "did you mean", from the same function, while the developer types. Nothing changes in the contract or the page.
- **AI:** a coding assistant writing prompts gets the error with the intended name, so it fixes its own typo in one step. A prompt an assistant runs never carries a silently broken placeholder.

## Alternatives considered

- **Any name-shaped brace that is not a parameter is an error.** It would catch more, but a prompt that writes `{placeholder}` or `{name}` as literal text would need an escape. Corvid strings have none for braces, and the multi-line form has no escapes at all, so it would mean new syntax, and `{{name}}` (today a brace around a placeholder) would change meaning. Refused: more syntax for a rarer case.
- **A warning.** Corvid makes mistakes errors, not warnings that scroll past. Refused.
- **Leave it as text.** The typo case is common and silent. Refused.

**Known limit:** a deliberate literal brace one edit from a parameter's name (`{nme}` beside a parameter `name`) is refused, with the rename as the way out. This is expected to be very rare and is accepted for a rule with no new syntax.

## Slices

- [x] PT-1 (2026-12-02). `corvid_ast::prompt_template::near_miss_placeholders` and its unit tests; the checker's error, with the next free code chosen when it is built in the single template and every role block; the reference (`grammar.md`'s prompt section, the error reference).
- [ ] PT-2. The editor's diagnostic from the same function (frontend development).

## Non-scope

- Placeholders with expressions (`{ticket.title}`): templates do not interpolate expressions, and this does not add them.
- Escapes for braces.
