# What five testers were told wrongly

Five AI testers built an application each on the nightly of 1 January. All seven parts worked for each of them, nothing was stored that should have been refused, and no answer differed between the interpreter and a built program. What they met was words:

- Two wrote an error `choice` with `|` before each option, as the errors chapter shows for a `type`. The parser expected a name and said "write a name such as `reviewer` here". It now says so once and reads the option, so nothing after it is called undefined. An option's value with no name is treated the same.
- The start check said "the Python it uses has `x.py` cannot be read as Python".
- The missing plugin's advice fitted a machine with Corvid on it, not a deployed server.
- Three saw a Rust warning about a type Corvid generates. A test holds a built server to none, and it passed in CI, where Cargo writes in colour and no line begins with `warning`. It asks for plain text now.
- The help under `E0603` blamed SQL for a limit that is Corvid's.

**Tested.** On Linux: each mistake in a `choice` or a `type` told once, and the program each message says to write, compiled; the sentence for a Python file that does not parse; the project board built as a server with no warning, a test that failed before; the parser, the checker, the words of other languages, a library that calls Python and the check of messages. **Not tested:** a server started without its plugin on another machine, and the full suite, which CI runs.
