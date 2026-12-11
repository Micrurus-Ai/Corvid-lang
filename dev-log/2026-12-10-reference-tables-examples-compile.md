### Excerpts in the docs can be compiled, and the tables reference's are

**Why.** The launch check found that no test compiles the reference's examples, and that 91 of 168 do not compile on their own. `docs/reference/tables.md` was the worst page: 20 of its 24 fail. Every one fails for the same reason. The page declares a table near its top and then shows a query, an agent or a write against it, forty lines later, without repeating the declaration. That is how a reference should read, and it meant none of those examples was checked.

Marking them as fragments would have been truthful and would have left them unchecked, which is where the browser chapter's twelve were left earlier today.

**What changed.**
- *A page can carry hidden context.* An HTML comment that opens `<!-- corvid-context NAME` holds declarations a reader does not see. A block opened with `corvid in NAME` is an excerpt, and the test compiles it placed after that context, as a saved file. A named context the page does not have is a failure.
- *The tables reference uses it.* Two contexts: `database` (the database alone, for excerpts that declare their own table) and `library` (the database and the seven tables the page's excerpts use). Fourteen excerpts are compiled against them. With the four whole programs, 18 of the page's 24 examples are now compiled on every change, where none was.
- *Six stay fragments, by name.* Three need an embedding model declared, which is another context to write. Three are not excerpts of a program at all: a file listing across two modules, a statement shown alone, and one line of a `database` block.

**Decisions.**
- *Hidden context, not repeated declarations.* Repeating the tables above every query would make the page three times as long and bury what each example is showing.
- *Named contexts, not "everything above".* Compiling an excerpt after every earlier block on the page breaks as soon as two blocks declare the same table, which a reference does on purpose to show variations.
- *An HTML comment.* It is invisible wherever the markdown is rendered and needs no tooling.
- Three tiers: an example is a claim to the reader that it works, whichever tier it shows. The mechanism is the same for a query, a route or a browser view.

**Proof.** `book_snippets_compile` with `docs/reference/tables.md` in its list passes. Before the labels, the same 20 examples failed `corvid check` one by one, each for a table declared elsewhere on the page.

The mechanism has a test of its own, `an_excerpt_is_compiled_after_its_named_context`: a context is read by its name; an excerpt fails alone, compiles after its context, fails after the wrong one, and a wrong excerpt fails even with the right one.

**Not tested here.** The examples are compiled, not run against a database. That a block naming a context the page lacks is reported is read from the code, not tested.

**To do next.** The launch check's "pages outside the test" gate counts a block by its opening line and must count `corvid in NAME` once its pull request has merged. The embedding context for this page. Then the other reference pages, and the browser chapter's fragments.
