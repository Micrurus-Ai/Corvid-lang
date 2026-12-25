# A local keeps one type across a branch

Market-readiness item 483, found by the native side while making item 481
native. It gave wrong results, so it went first.

## The bug

A name lives for the whole body: `word = ...` inside an `if` binds the same
`word` as the line before the `if`. The checker reads a body once, top to
bottom, and carried on with the type of the last binding it read. So this
passed `corvid check`:

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        word = "a" + "b"
    return word
```

With `flag` false the interpreter returned the `Int` 1 from an agent
declared to return a `String`. The same happened

- in an `else`;
- in a loop body, for a name bound before the loop: a read earlier in the
  body found the new value on the next pass, typed as the old one;
- in a loop body, for a name first bound in it and given another type part
  way through: a `break` or `continue` between the two left the first value
  for the code after the loop;
- in a match arm, whose pattern binds a name the same way `=` does
  (`Some(word) -> ...` binds the `word` from before the `match`);
- after a `match` whose arms bind one name to two types (`Ok(v)`, `Err(v)`):
  `return v` read the type of the last arm, whichever arm ran.

A build refused these shapes by name (the native side's guard), so the two
engines disagreed about the same program.

## The rule

**Inside an `if`, an `else`, a `for` or `while` body, or a match arm, a name
that already holds a value can only be given a value of the same type.**
Outside every such block, binding a name again to another type stays
allowed, as it always was: nothing can skip that line, so everything after it
sees the new value.

**A name a match pattern binds that held nothing before the `match` belongs
to the arms.** Each arm that binds it has its own, of its own type, and the
arms are not compared, so the common shape stays as it is:

```corvid
agent size(r: Result<String, Int>) -> Int:
    return match r:
        Ok(v) -> v.length()
        Err(v) -> v
```

Only a read of such a name outside the arms that bind it (after the `match`,
or in an arm reached when an earlier arm's guard failed), where the arms gave
it different types, is refused, with `E0272`:

```text
[E0272] error: the arms of a `match` above give `v` the types `Int` and `String`, so here it could hold either
  help: use `v` only inside the arms that bind it, or give each arm's value its own name, such as `Ok(count)` and `Err(reason)`
```

A later `match` may bind the same name afresh to another type. Binding it with
`=` outside every block settles it: from there it holds that value.

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        word = "a" + "b"
    return word
```

```text
[E0271] error: `word` holds `Int`, and inside this `if` it would hold `String`
  help: give the `String` a new name: when this `if` is skipped, left part way or run again, `word` still holds the `Int`, and code reading it as `String` would get the `Int`
```

The fix the error gives is a new name:

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        text = "a" + "b"
        return text
    return "none"
```

What stays allowed:

```corvid
agent label(flag: Bool, raw: String) -> String:
    # Straight-line code may give a name another type.
    text = raw
    text = text.trim()
    size = text.length()

    # The same type in both branches, read after them.
    if flag:
        result = "yes"
    else:
        result = "no"
    return result

agent keep(items: List<Int>) -> List<Int>:
    # A list that starts empty and grows in a loop: `[]` and `List<Int>`
    # hold the same values.
    kept = []
    for item in items:
        kept = kept + [item]
    return kept
```

"The same type" is one the two types both fit: each is assignable to the
other (`Type::holds_the_same_values_as`). That lets a list written `[]` grow
into a `List<Int>`, and refuses everything that changes what a value is:
`Int` and `Float`, `String` and `Grounded<String>` (a branch that gave a
plain value would have let the checker treat it as sourced), a `Tainted`
value and a trusted one, and a function that does things beside one that
does not.

## Alternatives considered

1. **The join after the branch, refusing a later read** (flow-sensitive).
   After the `if`, `word` would be "an `Int` or a `String`", and only a read
   of it would be refused. It accepts a few more programs (a branch that
   gives the name a new type and returns at once). It was not chosen:
   - the error lands on the read, often far from the line that caused it,
     and has to explain a path the reader cannot see;
   - loops need the type at the top of the body to be the join of every way
     into it (entry, the end of the body, each `continue`) and the type after
     the loop the join of every way out (each `break`), a fixed point the
     single top-to-bottom pass does not compute; a second model of control
     flow beside the checker's one record of a name's type is what rule 7
     forbids;
   - each new kind of block (a future `try` with statements, a new loop) would
     need its own join written correctly, where this rule needs one line.
2. **Give each block its own names** (a name first bound in a branch is gone
   after it, a pattern's names live only in their arm). This changes what
   working programs compute: `if c: result = "yes" else: result = "no"` then
   `return result` would stop compiling, and a pattern that reuses an outer
   name would stop overwriting it. A change of meaning for correct programs
   is the rarest kind under the stability page and was not needed.
3. **Refuse only a name bound before the block** (the first form of option
   (a)). It misses the loop with `break`, where the name is first bound inside
   the block.

The chosen rule is checked where the checker already records a name's type
(`local_types`), through one function, `bind_local`, that every `=` binding
and every pattern binding calls, and one, `read_local`, that every read of a
name calls. The blocks around the code are a stack the
`if`, loop and match checks push and pop. No scope is modelled twice.

## Each kind of block, checked

| Block | Before | Now |
| --- | --- | --- |
| `if` without `else` | wrong type after it | refused |
| `else` (and `elif`, which is an `if` in an `else`) | wrong type after it | refused |
| nested `if` | wrong type after it | refused |
| `for`, `while`, name bound before the loop | wrong type on the next pass | refused |
| `for`, `while`, name first bound in the body, retyped before a `break` or `continue` | wrong type after the loop | refused |
| a match arm's pattern rebinding a name from before the `match` | wrong type after the `match` | refused |
| two arms binding one new name to two types, read only in the arms | correct | allowed: each arm has its own |
| the same name read after that `match` | wrong type | refused, `E0272` |
| `atomic:` | straight line: nothing leaves it part way but a `?`, which leaves the agent | unchanged, allowed |
| `try ... else` | an expression; its failure name is new to the fallback | nothing to check |
| a lambda | its body is one expression; its parameters and the names its patterns bind are its own | nothing to check |
| straight-line code | allowed | allowed |

## Three tiers

- **Backend:** the value a route or agent returns has the type it declares,
  on the interpreter and in a build alike.
- **Interface:** a page reads an action's result by its declared type; a
  wrong-typed result would have reached the page as the wrong kind of value.
- **AI:** an assistant calling a declared action gets the type the action
  declares. Nothing new is exposed.

## Native code

A build refused these shapes with its own guard. The checker now refuses
them first, so `corvid check` and `corvid build` give the same error and the
guard is no longer reached by a program that checks.

## Stability

[What may change](../stability.md), "New refusals". Each refused program
could return, pass or compare a value as a type it was not. Some refused
programs were correct as run: a branch that gives a name a new type and
returns at once. The checker cannot tell those from the wrong ones
without the flow analysis set aside above; the fix is to rename, which the
error says. They are listed in the release note.

## Out of scope

- Telling the reader which earlier line gave the name its type (the error
  names the type; a second span would point at it).
