# A character is written by its number

An AI tester of the fourth round compared an amount of money with a text, and the test failed on a no-break space. The message was good: it showed `"12\u{a0}345,60\u{a0}zł"`. Pasted into the test, that was "invalid escape sequence `\u`", with no list of the escapes there are. The tester ended by writing the raw character with a Python script, so the test held a character nobody can see.

**Decided.** `\u{a0}`, in both kinds of text: the form Corvid's own messages already show, and the one Rust, Swift and modern JavaScript write. One to six hexadecimal digits, and a number that is no character is refused. **Considered:** `\u00a0`, four digits with no braces, as Python and JSON write it. It cannot name every character, and it would be a second form for the same thing.

No program that compiled reads differently: `\u` was an error.

The grammar page said that a text in `"""` is raw. It never was; the page now says so.

**Tested.** On Linux: the lexer, both kinds of text, what a message shows read back, seven numbers that are no character, and that each escape the help lists is one a text can hold; one program with three numbered characters, the same on the interpreter and as a built binary. **Not tested:** the editor's colouring of the new escape.
