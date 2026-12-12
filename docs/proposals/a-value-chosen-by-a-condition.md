# A value chosen by a condition

Status: built 2026-12-11. [Breadth test](../launch/breadth-test.md) finding 6.

## What was missing

Every application chooses one of two values by a condition: a label, a plural, a default. In Corvid that took a `match` over `true` and `false`, on four lines:

```corvid-fragment
state = match book.finished:
    true -> "finished"
    false -> "to read"
```

A developer coming from Python or TypeScript reaches for a one-line form in the first hour, and `if` in a value position was a parse error that did not say what to write.

## The form

```corvid-fragment
state = "finished" if book.finished else "to read"
label = count.to_string() + (" book" if count == 1 else " books")
size = "small" if n < 10 else "medium" if n < 100 else "large"
```

`a if condition else b` is `a` when the condition holds and `b` when it does not.

- Only the chosen side runs: `0 if people == 0 else total / people` never divides by zero.
- The condition is a `Bool`. There is no "truthy": `"some" if count else "none"` is a compile error.
- Both sides have one type, as the arms of a `match` do.
- `else` is required. A value has to be something in both cases.
- The `else` side may itself be chosen by a condition, which chains without brackets.

It binds more loosely than `or`, so `a if x or y else b` reads as it looks, and inside a larger expression it is written in brackets.

## Why this spelling

- **It is the spelling Corvid's readers already know.** Corvid's surface is Python-flavored (`and`, `or`, `not`, `x = 42`), and this is Python's form word for word.
- **It reads as a sentence**, with no symbols: "finished if the book is finished, else to read".
- **It matches `try`.** `try answer(q) else "no answer"` already puts the usual value first and the other after `else`.
- **It adds no keyword.**

## Alternatives considered

- **`if condition: a else: b`**, the statement's shape used as a value. A colon after an expression already opens an indented list of children in a view, so the two would be told apart only by what follows; and it reads as a statement that forgot its lines.
- **`if condition then a else b`.** Clear, but it needs a new word, `then`, that nothing else in the language uses.
- **`condition ? a : b`.** Symbols where words do, and `?` already means "pass a failure up".
- **Leave it to `match`.** `match` stays the way to choose among several cases or to take a value apart. For two values and a condition it is four lines where one sentence does, and the breadth test shows it is the first thing a new developer trips on.

One obvious way: a two-way choice by a condition is written with `if ... else`; `match` is for cases.

## How it is built

The parser reads the form as the `match` it stands for, with a `true` arm and a `false` arm. Every later stage (checker, effects, cost, replay, both back ends, the editor) already handles that, so there is no second implementation to drift.

Known costs, both filed:

- A type error inside the form is worded as the `match` it becomes ("match arm").
- **A chain is not compiled yet.** Compiled code does not take a `match` inside a `match` arm, so `a if x else b if y else c` runs on the interpreter: `corvid run` falls back to it and says so, and `corvid build` refuses the program and names the line. The single form, and the form inside a larger expression, compile.

## Across the tiers

- **Backend:** defaults and labels in one line, inside `calc`s that stay pure.
- **Frontend:** a view's text or class chosen in place: `ui.text("1 card" if n == 1 else n.to_string() + " cards")`.
- **Assistant:** nothing new is exposed; a prompt's argument can be chosen the same way.

## Non-scope

A statement form on one line; a form without `else`; pattern conditions (`if let`).
