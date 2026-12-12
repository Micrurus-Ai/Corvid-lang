### The browser checker is held to what `corvid check` says

**Why.** The playground checks a visitor's program with the browser checker. A program must not be fine in the browser and wrong on the visitor's computer, or the reverse, and nothing held the two together.

**What changed.** A test in the compiler's own suite gives the compiler and the browser checker the same programs and requires the same errors, message for message: ten programs broken in the ways a first edit is broken, and every tour example. No code changed; the two agreed.

**The difference that stays, by name.** The compiler evaluates constant expressions that call calcs while compiling, which needs the interpreter, and the interpreter does not run in a browser. So `E0269` and `W0213` are the compiler's alone. A third test holds exactly that, and is written to fail when the browser gains constant evaluation, so the stated difference is removed rather than forgotten. I had listed full agreement as a slice in the playground proposal; the proposal now says what is true.

**Tested.** Three tests, all passing on the first run. This is a guard, not a fix: there is no "before" in which it failed.

**Not tested.** Warnings are not compared, only errors. Programs that import other files are not in the set.
