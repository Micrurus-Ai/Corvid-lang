### A chapter that builds one whole small application

**Why.** Five AI testers each built an application of their own on 0.2.4. All five learned how from the source `corvid new board` writes, not from the book. Forms and actions are about 600 lines into the browser chapter; the `identity` block, `actor` and `Caller` were explained nowhere they looked; the way from the quickstart to "a page with a form" was a 119 KB chapter. One said a person working from the documentation alone "would have had a harder time" (readiness items 101, 160, 164).

**What this change does.** A new chapter, "Your first application", builds one program in eight short parts: a table, a type with rules, a step by a model with no key, actions and the four forms of `requires`, the `identity` block line by line with what each decides, an approval, the page, and a test. It ends with the whole program and how to try it with two people. The quickstart and the book's contents point to it. It says what is not built where a reader would meet it.

The program is the one a tester wrote and ran end to end on 0.2.4, kept nearly as it was.

**Tested.** The whole program is compiled by the test that compiles the book's examples, with the standard library resolved, and the chapter is in that test's list. The behaviour it describes (the refusals, the approval between two people, a recorded answer read without a restart) is what the testers saw on the published 0.2.4.

**Not tested.** The chapter followed from an empty directory by a person or an agent after it was written: that is what the next round of testers is for. Two sentences describe changes still in review (a test's own database, and that the role an approval names must be able to decide).

**Still open.** The browser chapter itself is not reordered, and the authentication guide is still written for the people who build Corvid.
