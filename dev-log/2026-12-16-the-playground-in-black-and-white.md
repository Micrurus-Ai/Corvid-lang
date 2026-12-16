### The playground, redrawn: black and white, a few examples first, the answer beside the code

**Why.** The owner's review of the live playground on 2026-12-16: not premium, not easy to use, and the notes cannot be read. Each note was the catalog's paragraph for a feature, up to 180 words in grey with words in capitals. The list led with agent safety. The answer sat above the program. The owner then chose the look over five sketches: black and white only, a centred two-line headline, one window (issue #710).

**What this change does.**
- **A few examples first.** Six tabs under the headline, in a newcomer's order: a whole application, a table, one action for every caller, a calculation, an approval, who may call. The whole list of 54 is one press away, with its search box.
- **Short notes.** Each opening example has two plain sentences. Any other example opens on the first sentence of the catalog's description, with the rest behind "More"; nothing is lost.
- **One window.** The file name and "Try this" in its bar, the program on the left, what Corvid says on the right. "As written" is the first choice and is pressed until an edit is.
- **A pressed edit shows its line.** The first line Corvid points at is brought into view inside the program's box.
- **Black, white and greys.** Nothing is said by colour alone: an error is a filled mark with a cross and its words, a pass is an outlined mark with a tick; in code, the language's words are bold and quoted text, numbers and comments are grey.
- A name in backticks in the checker's message is shown as code, as it already was in a note.

The checker, the examples, the suggested edits and the recorded run are unchanged. So are the ids the tests use.

**Tested.** Built here from this branch with the pinned wasm-bindgen. The page check without a browser passes, with new checks that every opening example is in the catalog, that its note is at most forty words, and that every other example's first sentence and "More" make up its whole description. The browser suite passes, 13 tests: the 10 there were, two changed for the new layout ("As written" is pressed after putting an example back; the whole list opens on a press), and three new (the six tabs and a short note; "More"; the answer beside the program on a wide screen). The suite covers a phone's width and the dark look. On Linux, in Chromium.

**Not tested.** A screen reader. Firefox and Safari. The live site: this change is not published; publishing is the owner's go-ahead.

**Still to do, filed with #710.** Only the first example has suggested edits, and their wording is long; the other five opening examples need two or three each, written short. The board's built-in look is to follow the same black and white, in a proposal of its own.
