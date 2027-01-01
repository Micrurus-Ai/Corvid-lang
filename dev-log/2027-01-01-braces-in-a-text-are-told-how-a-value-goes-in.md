# Braces in a text are told how a value goes in

`"hi {name}"` is how a value goes into a text in most languages, and into a prompt in Corvid. Anywhere else Corvid wrote the braces out and said nothing, so a first app answered `hi {name}`. It was found while trying a newcomer's mistakes.

**Decided.** A warning that stays one (`W0219`), not an error and not in the list of what stops compiling: a text with braces is a correct text. It speaks only where the name, or the start of `book.title`, is one the line can read, so JSON, CSS and a placeholder of another tool say nothing.

**Where a program fills the text itself, nothing is said:** the same call takes the value, the file has `"{name}"` alone, or the method gives braces a meaning (`record_text`, `replace_regex`). A component's own `text("Pages: {pages}")` is not read by this rule.

**Considered:** giving `{name}` its value in every text. It would change what programs that compile today print, and `+` already says it, so there would be two ways. It was not taken.

**Three tiers.** One rule in the checker, so a page, a route's answer and an agent's text are told the same.

**Tested.** On Linux: the warning and the line it writes, which is checked in turn; a field, a text with quotes, a name of a route's address; the texts that are filled and say nothing; the checker, the resolver, the error reference, the contract, the language server, the book's examples and the check of messages. All 366 `.cor` files of the repository were checked with the new build, and none is warned about (255 of them compile on their own). **Not tested:** how an editor draws it, and programs that hand such a text to a function of another file that fills it from elsewhere, which are warned about.
