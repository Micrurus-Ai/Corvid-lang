# The browser chapter starts with one page

**Date:** 2026-12-18. Readiness item 101, issue #997.

## What was wrong

The browser chapter is 1,376 lines. It opened on a project template and then pure view functions. A served page with a list, a form and a table, which is what most first applications need, was spread over sections hundreds of lines in.

## What was built

A first section, "One page with a list, a table and a form": one whole program of 22 lines, a few points on what each part does, a link to [Your first application](../docs/book/21-your-first-app.md) for the same page on a database, and links into the rest of the chapter. Nothing after it moved, so existing links into the chapter still work.

The program is a `corvid` block, so the book test compiles it.

**Alternatives considered.** A separate short chapter: the book already has chapter 21 for a whole app, and a third place for forms would be a second spelling of the same lesson. Moving sections up: it would break links and reorder a reference that other pages point into.

## Found on the way

A refused route form (`route POST "/books" form Book`, a field that breaks its `where`) answers with a 400 page that says "form param `title`: an empty value is not text of 1 to 80 characters". It does not come back holding what was typed, as an action form does since #800, and "form param" is internal wording. The section says only what happens today. Passed to the Desktop session to file.

## Tested

On Ubuntu 24.04 (WSL2):

- The program was checked, served with `corvid serve`, and driven in Chromium: the page shows the list, the table and the form, and posting the form shows "Middlemarch by George Eliot".
- A refused post with `curl` gave the 400 page quoted above, so the section describes that and not a filled-in form.
- `corvid serve` listens on 127.0.0.1:8080 when no address is given, as the section says.
- `book_snippets_compile` (6) passes. With `ui.table` misspelt in the new block it fails at `19-browser-views.md:7`, so the block is compiled.
- `the_books_saved_form_is_not_sent_twice` (1) and `messages_name_no_internal_tasks` (5) pass.

Not tested:

- The page's heading. The binary used was built before #976 merged, so the screenshot has no heading. The section's sentence about the heading is held by #976's tests.
