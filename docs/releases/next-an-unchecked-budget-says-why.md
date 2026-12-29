# An unchecked budget says why

This page is the record the next release's notes copy under its own heading, because a program that compiled in silence on 0.2.7-beta.2 may now print a warning. It is not a release's notes by itself.

## What changed

An agent with `@budget` whose worst-case cost the compiler cannot work out now gets warning `W0252` on its `@budget` line, naming each reason (for example, a prompt with no `max_tokens`). `corvid check`, `run`, `serve`, `build` and the editor show it.

## Who is affected

A script or test that expects no output from `corvid check` or `corvid build` for such a program, or that fails on any warning.

## What to do

Give each named reason a bound to have the budget checked while compiling, or leave it: the program still compiles, the exit status is unchanged, and the budget is held while the program runs, as before.
