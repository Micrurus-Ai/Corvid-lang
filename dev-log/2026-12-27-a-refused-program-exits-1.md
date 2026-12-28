# A refused program exits 1 from `corvid build`

Readiness 448, found with 701. Every error that left `corvid` through `main` exited 2. A refused program that a command reported as diagnostics exited 1. So a build with no agent to start with, a build whose page-script asset route clashes with a route of the program, and a library build that cannot carry its Python all exited 2, the status of a missing file or a flag a command does not take. A script could not tell "change the program" from "the command could not do its work".

## The rule

- 1: the command refused the program, which has to change.
- 2: the command could not do its work.

`corvid_driver::refused` decides it in one place. An error made with `refused(words)` carries a `Refused` mark through any context it is wrapped in, and `corvid`'s `main` exits with `exit_status(&error)`. The command reference says so in its overview.

## Marked as refusals

- the build's no-entry sentence;
- code generation's no-entry error;
- the two libraries that cannot carry or call Python yet;
- the asset route a page script would take.

Two others stay 2 because they are flags misused, not programs refused: a job runner built with `--with-tools-lib`, and `--python-from` without a bundle.

Alternatives considered: making each refusal a diagnostic with a code. Rejected: the sentences give a line to paste across several lines, which a diagnostic's single message and source span would split, and the build's three tests of those words would change for no gain to a reader.

## Not done

`corvid serve` refuses the same asset route clash with exit 2. That is Desktop's area and was told. The command reference says the rule holds for `corvid build` and `corvid run` and that other commands still exit 2 for some refusals. The widening is on the readiness list.

## Tested

- `a_program_with_no_main_is_told_alike`: the build now exits 1. It exited 2 before.
- `a_library_calls_python`: both library refusals exit 1.
- `refused`'s unit test: a refusal exits 1 wherever it is wrapped, and any other error 2.
- driver lib 368. Missing file 2 and type error 1, by hand.
