### One list of the words an editor colours

**Why.** The owner asked whether a developer sees the same colouring in the playground as in their editor (2026-12-11). They did not. The playground had a keyword list I wrote that day; the VS Code extension has its own, kept by hand, and it had fallen behind the language: `choice`, `table`, `database`, `action`, `where` and others were plain text in an editor. Two hand-kept copies of "what is a Corvid word" drift from each other and from the language.

**What changed.**
- `corvid_syntax::coloured_words` is the one list. Reserved words are the lexer's own keyword table, now exposed as `TokKind::KEYWORDS`. Clause words are a short list of words the parser reads in context that open a declaration or a clause.
- The playground keeps no list. The browser checker exports `colouredWords()`, and the page colours with what it reports.
- The VS Code grammar is held to the list by a test: every word must be named in one of its patterns. It was missing 21; they are added, in the declaration pattern and a new clause pattern.

**Decisions.**
- *Colouring without parsing cannot tell a clause word from a name.* `table` opens a declaration and is rarely a name, so it is listed. `text`, `state` and `status` are read in context by the parser too, and listing them would paint ordinary variables.
- *`body`, `form` and `query` are left out,* found by looking at the page in a browser: a route's line reads `body` as a clause word and the same route then uses `body` as its input's name. It was being coloured as a keyword in `add_card(body)`.
- *The exact shades in an editor stay the developer's theme.* What is held together is which parts are coloured as what.

**Tested.** The reserved list is exactly what the lexer reads as keywords. Each clause word is not reserved and appears in the parser's own source. The editor grammar names every word: the test failed on 21 words (24 before it was taught the `\bword\b` form used for `and`, `or`, `not`), and passes after they were added. In Node, through the built checker: every reported word is coloured, and given no words the page colours none. The extension's own verification passes. In headless Edge: the page loads and colours the opening example.

**Not tested.** The grammar was not loaded in VS Code: the test reads the file, it does not render it. Words the parser reads through patterns the test's witness does not see are not checked for completeness; the clause list is chosen, not derived.

**Left.** A parser that reports which names it read as clause words would let both places colour exactly, including `body` on a route's line and not in its block. Filed with the next list update.
