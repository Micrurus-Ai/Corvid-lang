# An unused parameter is warned about

2026-12-17. Market readiness item 191, its third point.

## What was done

A parameter a function never reads gets warning W0214, "`total` never uses its parameter `note`". The help reads "remove it, or name it `_note` to say it is unused on purpose".

It is given only for an agent or a calc that **the program itself calls**, where every call is the author's to change. Not warned about:

- what is called from outside with a signature it does not choose: an action (forms, programs and assistants call it), a page's event handler, an approver, `main`;
- a prompt, a tool or a mock;
- an agent exported to C;
- a name starting with `_`.

## Decided while building

The first version warned about every agent. Run over the repository's own examples it gave four warnings, and three were wrong: two page event handlers and an approver, whose signatures the interface or the approval host sets. The fourth was an action, whose inputs are its public contract. Limiting the warning to functions the program calls left none of them. That is the version shipped.

W0212 was already `LambdaKeywordDeprecated`. The test that every code names one kind caught the clash, and the code is W0214.

## Tested

- `corvid-types` `tests::unused_parameters` (new): a called calc's unused parameter is warned about with its code and help; `_reason` is not; an uncalled agent and an action are not. 604 checker tests passed.
- The driver's diagnostic-code and error-reference tests passed; `errors.md` gains the W0214 row.
- Run by hand over the examples, the standard library and the corpus: no warnings.
- Not tested: an `extend` method's parameters. Methods are not checked yet.
