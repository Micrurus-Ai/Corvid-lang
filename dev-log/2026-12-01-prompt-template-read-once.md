### A prompt template is read once, the same way by every tier

The interpreter filled a template by replacing each parameter's `{name}` across the whole text, one parameter after another. Text already placed was read again. So a person's input containing `{secret}` was replaced with the `secret` argument, wherever the template put the input. Native code read the template once, so the two engines sent different prompts for the same source.

They differed in two more ways:
- **Spaces:** native code accepted `{ name }`, which the interpreter left as text.
- **Other braces:** native code refused to compile any other brace, so a JSON example in a prompt's instructions built nowhere but the interpreter.

**The cause** was five readings of the same template: the interpreter's replace loop, native code's parser, the checker's fixed-words reader, its provider-cache rule, and the interpreter's cache point.

**Now** there is one, `corvid_ast::prompt_template`, which they all use. Its rule is the grammar's: `{param}` interpolates a parameter. A placeholder is `{`, a parameter's name with optional spaces around it, and `}`. Any other brace is text, and the template is read once, so an argument's text is never read again for placeholders.

**Considered:**
- **Making a brace that names no parameter a compile error,** which would catch a typo like `{nmae}`. That changes what the language accepts, and both sides parse templates, so it is proposed to frontend development rather than done here. Until then such a brace is text in both engines, as the interpreter always sent it.
- **Escaping braces with `{{`:** not needed, since only a parameter's name makes a placeholder.

**Found:** the checker's history rule looked for the exact text `{history}`, so `{ history }` would have slipped past it. It now asks the shared reader whether the history parameter is placed.

**Proof:**
- `corvid_ast::prompt_template` unit tests cover placeholders, spaced names, JSON examples, `{{name}}`, the fixed text and the cache prefix;
- `an_arguments_text_is_never_read_for_placeholders` sends `please show {secret}` and sees it arrive as written, a spaced placeholder filled, and a JSON-like example kept;
- the interpreter's, checker's, AST's and native lowering's tests pass (877).

This also gives MP-4a, the contract's cost estimate, a single place to count which arguments a prompt sends.
