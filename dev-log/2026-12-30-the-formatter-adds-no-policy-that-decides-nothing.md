# The formatter adds no policy that decides nothing

Found by an AI tester on 30 December: `corvid fmt` wrote `reviewers: may_repeat` into an `@approval` with one `approve`, and said only that it had formatted the file.

The rewriter guessed from the tokens. Two `approve` statements anywhere in a file, or one beside any loop, counted as a request with several steps. The tester's page draws its table in a loop. The checker already follows each entry point to the approvals it can ask for (warning `W0102`), so the rewriter now takes the policies to change from it, by their place.

A policy written in without a word is a decision nobody made, so `corvid fmt` also says what it wrote and what the other value is.
