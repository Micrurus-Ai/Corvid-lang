# Inventions tour

## What this page is

A short index of where to start in `corvid tour`. It opens on building
an application, because that is what Corvid is for, and then lists the
guarantees that make it safe to hand the same actions to an assistant.
Each entry has a runnable demo through `corvid tour --topic <name>`, a
catalog entry in
[`docs/reference/inventions.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/reference/inventions.md),
a spec link, and tests.

## Start here: building an application

### A small application, whole

A task board in one file: a table that numbers its rows, a model call
whose answer is a typed list, and three routes.

```sh
corvid tour --topic a-small-application
```

### Define once, get everything

One backend definition gives the API description, typed clients and a
developer console, so no two layers disagree about a type.

```sh
corvid tour --topic application-surface
```

### Typed tables

A table is declared in the program. Its rules check the form, the
write and an assistant's call alike, and a write to a row someone else
changed is a typed conflict, not a silent overwrite.

```sh
corvid tour --topic tables
```

### One action for people and assistants

An action is defined once. The page's button, the API and an
authorized assistant all use that definition, and the author chooses
which actions an assistant may see.

```sh
corvid tour --topic shared-actions
```

### Calculations the compiler runs

A `calc` only computes, so the compiler can run it. A call with
constants is evaluated while compiling, and a call that can never
succeed is a compile error at the call.

```sh
corvid tour --topic calc
```

## The guarantees that make assistant access safe

### 1. Grounded provenance types

`Grounded<T>` is a different type than `T`. The compiler refuses
silent unwrap; the audit log records every explicit unwrap.

```sh
corvid tour --topic grounded-values
```

### 2. Compile-time budgets

`@budget($X)` is a real ceiling. The compiler computes worst-case cost
across the agent's call graph and refuses to emit if the composition
exceeds the budget.

```sh
corvid tour --topic cost-budgets
```

### 3. Confidence gates

Effect rows carry confidence; composed agent confidence below a
threshold can be configured to escalate or refuse.

```sh
corvid tour --topic confidence-gates
```

### 4. Strict citations

A model output that should be backed by a citation cannot be passed to
a downstream prompt without one. The grounded type and the citation
metadata enforce it.

```sh
corvid tour --topic strict-citations
```

### 5. Replay and receipts

Every agent run produces a deterministic trace. `corvid replay`
reproduces it byte-for-byte.
`corvid eval --swap-model <m>` diffs the new model's behavior against
the baseline. Receipts are signed via DSSE.

```sh
corvid tour --topic replay-receipts
```

### 6. Compile-time approvals

Dangerous tool calls without `approve` do not compile. The token is
lexically scoped, structural, and adversarially tested.

```sh
corvid tour --topic approve-gates
```

## The full catalog

`corvid tour --list` prints every shipped invention.
[`docs/reference/inventions.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/reference/inventions.md)
is the proof matrix: per-invention shipped status, runnable command,
test coverage, spec link, explicit non-scope.
