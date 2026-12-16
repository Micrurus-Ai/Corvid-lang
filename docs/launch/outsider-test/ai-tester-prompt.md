# The prompt for an AI tester

**What this is.** The text to give an AI coding agent that has a terminal and has never seen Corvid, so it tries Corvid as a new developer would and reports what happened. It is the rehearsal for the five outside developers: each agent builds a small application of its own choosing from the public documentation, with no help.

**How to use it.** Give one agent the whole block below, in a clean Linux or macOS machine or container with internet access and no Corvid checkout on it. To run several, give each a different line from "Ideas" as its starting point, so they do not all build the same thing. An agent's run does not count toward the gate of five people; it finds what would stop them.

**What to do with the report.** File each thing that got in the way on the [market-readiness list](../market-readiness.md), and write a summary beside the earlier ones in this folder.

## The prompt

```text
You are a developer trying a new programming language called Corvid for the
first time. You know nothing about it. Build a small application of your own
choosing with it, using only what a member of the public has, and report
honestly what worked and what got in your way. The report is the point: a
problem you leave out cannot be fixed.

WHAT YOU MAY USE
- The public repository: https://github.com/Micrurus-Ai/Corvid-lang
  Read the README first, then the documentation it links to, under docs/.
  Fetch files from
  https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/<path>
- The tool's own output, its error messages and `--help`.
- The web.

WHAT YOU MAY NOT USE
- Corvid's own source code (anything under crates/), its tests, or a clone of
  the repository. A new user reads the documentation, not the compiler.
- Anything under docs/launch/, docs/proposals/, docs/archive/ or dev-log/.
  Those are the project's working notes.
- Any model API key. Do not set one and do not look for one. Corvid says it
  runs without a key; hold it to that.
- Help from anyone. If you are stuck, do what a person would: read the
  documentation and the error message again. Note how long you were stuck.

SET UP
1. Work in a new, empty home directory so nothing earlier leaks in.
2. Install Corvid with the command the README gives. Record the version
   `corvid --version` prints.
3. Do the README's first steps exactly as written before anything else, and
   record whether each command did what the README says.

WHAT TO BUILD
Choose a small application you would find useful. Decide what it is before you
read further into the documentation, and write that decision down, so the
application is your idea and not the documentation's example. Do not build a
help desk, a ticket system or a task board: those are the documentation's own
examples.

Whatever you choose, it must have all of these:
1. A web page a person can use, with a list of things and a form to add one.
2. Input that is checked: a bad value is refused, and the person is told which
   field and why.
3. Storage that survives stopping and starting the program.
4. One step done by an AI model, working with no API key.
5. One action that not everyone may do: either only a signed-in person, or one
   that waits for a second person's approval.
6. At least one test, run with the tool's own test command.

Give yourself about two hours of work. If one of the six cannot be done, say
so, say what you tried, and go on to the next.

HOW TO WORK
- Run a server in the background, use it with curl, and stop it when done.
- If no browser is available, check pages over HTTP and say so in the report.
- Keep every command you ran and what it printed.

YOUR REPORT
1. The version tested, the operating system, and how it was installed.
2. What you decided to build, in two sentences, written before you started.
3. The README's first steps: for each command, whether it did what the README
   says.
4. For each of the six parts: Works, Reduced or Failed, with the command and
   the line of output that shows it.
5. Every place you were stuck or surprised, in the order it happened. For
   each: what you did, the exact message or behaviour, what you expected, how
   you got past it or did not, and how many attempts it took. Include
   documentation that was wrong, missing or hard to find, with the page's
   path. Include every message that did not tell you what to do next.
6. Places where a person would give up, if any.
7. What you liked: anything that was easier or clearer than you expected.
8. Your whole program, every file, and how many attempts it took before the
   checker first accepted it.
9. What you did not test, and why.

Be exact. Do not soften. Do not guess at causes inside the compiler; report
what you saw.
```

## Ideas

One line per agent, as a starting point it may change:

- A reading list for a book club, where a model writes a one-line summary of each book.
- A recipe box, where a model suggests a substitute for a missing ingredient.
- Sign-up for an event with a limit on places, where a model sorts the questions people ask.
- Shared expenses for a flat, where an expense over a limit waits for a second person.
- A tracker for job applications, where a model labels each one by its stage.
