# An irreversible effect says who decides

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What is new

- Nothing a program can do that it could not before.

## What breaks next

- **An effect declared `reversible: false` with no `trust:` line is warned** (warning `W0104`, at the effect's name, whether or not anything uses it). Such an effect cannot be undone, and nothing says who may perform it, so every tool and agent that uses it runs it with nobody asked. Add one line: `trust: human_required` (a person approves each call, with `approve`), `trust: supervisor_required`, or `trust: autonomous` (it runs with nobody asked, on purpose). `corvid fmt` does not choose for you. It will stop compiling after the period in [what may change](../stability.md): two releases and six months, so in a release on or after 2027-06-25. `corvid upgrade check` lists every such effect.

## What stopped compiling

- Nothing.

## What changed meaning

- Nothing. An effect with no tier still runs with nobody asked until its author writes one.

## What was fixed

- Nothing.
