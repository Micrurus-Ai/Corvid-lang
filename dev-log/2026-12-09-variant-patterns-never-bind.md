### A capitalized name in a pattern is a variant, or an error (market readiness, item 1)

**The bug.** A name standing alone in a `match` pattern was a variant when the resolver knew one by that name, and otherwise it bound the value. So a misspelled variant, or a variant of an imported type (which the importing file's resolver does not know), became a binding that matches everything:

```corvid
return match c:
    Redd -> "red"      # meant Red; matched every colour
    _ -> "other"
```

The program compiled with no warning and answered wrongly on both tiers. The report's two-file program printed `red,red` for `other,other`.

**Fix.** A capitalized name standing alone in a pattern tests for a variant and never binds. One that is not a variant in scope is `E0328`, naming the nearest variant when one is within two edits ("`Redd` is not a variant in scope; did you mean `Red`?"). A lowercase name binds as before, and `_` matches anything.

**Decision.** *Considered: a warning.* A warning leaves the wrong answer in the program. *Considered: no rule about capitals, and a "this arm makes later arms unreachable" check instead.* That catches the misspelling only when another arm follows, and reads the programmer's intent from arm order. The capital letter already says "this is a variant" in every Corvid program; the rule makes the compiler read it the same way.

**What this does not do yet.** A variant of an imported type is still not usable in a pattern or an expression: with this change that is a compile error and no longer a wrong answer. Making imported variants usable is items 2 and 3, with a proposal.

**Proof.** `crates/corvid-driver/tests/variant_patterns.rs`: the misspelling, the report's two-file program, and what must keep working. Before the fix the first two compiled. The resolver, syntax, checker, IR, interpreter and driver suites pass, which also shows no existing program in the corpus bound a capitalized name.

**Not checked.** The examples, the book's snippets and the tour outside those suites.
