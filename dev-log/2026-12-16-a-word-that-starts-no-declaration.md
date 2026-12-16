### A word that starts no declaration is told today's declarations

**Why.** An AI tester building its own application wrote `def` and was told to expect "agent, tool, prompt, server, eval, test, fixture, mock, type, session, memory, import, extend, effect, @annotation". That is an earlier Corvid's list: it has no `calc`, `action`, `table`, `database`, `choice` or `identity`, all of which the tester's program used.

**What this change does.** The message names the declarations a first application is made of, most used first. A word another language starts a function with (`def`, `function`, `func`, `fun`) is told Corvid's two: `calc` when it only computes, `agent` when it does something.

**Tested.** Three new parser tests: the message names the thirteen words; every word it offers does start a declaration, so the list cannot go stale by offering one that does not; `def`, `function` and `func` are told `calc` and `agent`. The parser's 284 tests pass. The first two fail on the old message, which lacks `calc`; I did not run them against it.

**Not tested.** The message through `corvid check` by hand.
