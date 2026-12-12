### Documentation fixes from the breadth test

**Why.** Four of the breadth test's findings were the documentation saying something other than what the language does (findings 3, 13, 19 and part of 23).

**What changed.**
- *One spelling for a set of options.* 21 declarations written `type X:` with `|` are now `choice X:` in three example programs, five book chapters and five reference pages. The types chapter opens with `choice`, and a reader no longer meets the older form first.
- `text.parse_decimal()` is in the decimal page's conversions table, not only in the prose above it.
- The time reference said table columns of time types were still to come. They are built; the sentence points to the tables reference.
- The grounded chapter listed `unwrap_discarding_sources()` under "Planned" and, a page earlier, as built. It is built, and the chapter says so once. It also says plainly that a program cannot yet read a value's sources.

**Decision.** The older spelling still compiles and is not yet a deprecation with an automatic rewrite; that is a language change and is filed, not slipped into a docs PR.

**Tested.** The docs example test compiles every changed page (55 pages); the examples gallery, the tour, the docs drift test and the launch check's pull-request gates pass; the test that runs the reading-list example passes.

**Not tested.** `docs/reference/invention-catalog.md` and `inventions.md` blocks are compiled only where the docs test lists them.

**Found.** From a directory with a `src/` folder and no `corvid.toml`, `corvid check src/main.cor` answers "no project manifest ... pass a source file", though a source file was passed. Filed.
