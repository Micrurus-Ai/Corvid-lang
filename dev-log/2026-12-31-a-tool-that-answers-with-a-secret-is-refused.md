# A tool that answers with a secret is refused when checked

## What it is

A program's own tool, or an imported Python function, could be declared to answer with a `Secret`. Its answer arrives as JSON, which has no secret, so the call failed when it ran. `corvid check` now refuses the declaration. This finishes item 1011; the trace part came first.

## Decisions

- **An error where no answer can work, a warning where some can.** `-> Secret` never worked. `-> Option<Secret>` works while the function answers `None`, so refusing it at once would break a program that runs. It is a warning in `STOPS_COMPILING`, dated as W0704 is.
- **What is not known to always hold a secret is only warned about.** The walk that decides "always" names the wrappers it is sure of. A wrapper it does not name gives a warning, so a new wrapper cannot refuse a program that works. Whether a type holds a secret at all is still asked through `Type::parts`, which has no catch-all, so nothing is passed over.
- **One list of the tools the runtime answers for.** `secret` and `random_token` are the two that can answer with a secret. The runtime had that list. It is now in `corvid-types`, where the checker can read it, and the runtime calls it. It holds each tool's answer too: a program that declares `tool secret(name: String) -> Login` is refused. The names count for a tool only. A Python function named `random_token` is called in Python, so it is refused too; the automated review found that the first version let it through.
- **A code of its own, E0120, and not E0105.** E0105 says a secret's text would leave the program. Here it could never come in.

## The other ways a tool is answered

- **A `mock` in `corvid test`** can answer with a secret from `random_token`, so a test of such a tool passed. The program it tested could not run. The release note says that such a test stops compiling.
- **An MCP server** answers through `mcp_call`, declared to answer `Result<String, String>`. No program can declare another answer for it.
- **A connector operation** that answers with a secret was already refused (E0105).
- **A built program** refused to build with a tool that answers with a secret and is called (E1001).

## Tested

On Windows:

- Six new tests of the checker: each type that is refused, each that is warned about, the two tools the runtime answers, a Python function, an added method, and a `Secret` parameter, which stays allowed. One new test of a record imported from another file.
- By hand with the built command: `corvid check` refuses, warns and passes the programs in the release note and the learning; a program using `secret` and `random_token` checks and runs; `corvid upgrade check` lists the warning.
- The library tests of the checker, the interpreter and the runtime: 2,499 pass. The driver's library tests and its 17 test files nearest to this: 516 pass. The 22 nearest test files of the command: 77 pass.
- The workspace check, the corpus and the launch check.

## Not tested

- The other test files of the driver and the command, and Linux, until the pull request's own run.
