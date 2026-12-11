### The steps `corvid new board` prints now work as printed

**Why.** Breadth-test finding 14: the last printed step was `corvid serve src/main.cor`, which stops with "missing OAuth client id for provider `google`". A first visitor types what the command prints, so the first run of the launch demo ended in an error.

**What changed.**
- The printed steps are `corvid migrate up`, the seed run, and `corvid serve --dev-sign-in`, followed by the address to sign in at and what to tick.
- The project's README and the CLI reference give the same commands, in the short form a project directory allows.

**Decision.** The printed serve step uses the development sign-in, because it is the only one that works with no account anywhere. The README still says how to serve it for other people.

**Tested.** A new test reads the commands out of the printed steps and runs each one in the new project, checks the README gives the same commands word for word, signs in at the printed address and opens the board with its cards and move buttons. Run without the change it fails at the serve step; with it, it passes.

**Not tested.** The default port in the printed address (8080) is not checked: the test serves on a free port so it can run beside others.
