# Unsourced text is never taken for a constant

## What it is

`"Summary: " + doc` keeps the source of `doc`, because the text beside it is the program's own. A name for such a text counts the same, as long as nothing else is ever written to the name. Two ways of writing were not seen, and through both, text with no source was returned as `Grounded`:

- **Taking a record apart.** `head = "A"`, then `Note { text: head } = note`, then `head + doc`.
- **A list written into by another way.** `names = ["bird"]`, then `other = names` and `other[0] = note`. A list is a shared cell, so an agent it is passed to, or a record it is put in, can write into it too.

The first was found by reading, in a review of #930. The second was found while fixing it. Each compiled before.

## Decisions

- **Every statement is listed in the check,** with no catch-all, so a new kind of statement that writes a name has to be placed.
- **A named list is a constant only where it is read:** beside an operator, by its own methods and items, in a `for`, as the answer, or under a second name that is only read. Anything else, a call it is passed to included, rules it out. Following what a callee does to a list would accept a few more programs, for a rule harder to explain.

## What it changes for a program that compiles today

A program that shares a named list and then puts it beside a grounded list, for a `Grounded` result, is refused with E0267 now, also where nothing wrote into it. Writing the list in place, or a second list for the other use, compiles.

## Tested

On Linux:

- the 825 unit tests of `corvid-types` and its other tests;
- `grounded_local_constants`, `grounded_method_arguments` and `grounded_operands`, 15 tests, the first two of them new: nine ways to write into a name or a list are refused, and three ways to read a list compile.

A build from before the change accepted five of those nine with no error: both ways to take a record apart, a second name for a list, an agent that writes into it, and a record that holds it. The other four were not tried on it.

## Not tested

The rest of the suite, before the pull request's own full run. Windows and macOS.
