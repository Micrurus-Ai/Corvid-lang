### Native code runs built-in methods on grounded values (grounded methods GM-2)

GM-1 made built-in methods work on grounded values on the interpreter, and native code refused such a call by name. Now a native binary runs them and the result carries its sources.

**What runs natively:** a built-in method whose grounded operands are heap values: strings, records, lists. `row.text.trim().to_upper()`, `row.text.contains(word)` and `label.replace("NAME", row.text)` all keep their sources. A method on a grounded number or boolean, such as `count.to_string()`, is still refused by name: a native grounded number is a bare number whose sources sit in one "most recent scalar" slot, so they cannot be found from the number. Running it with that slot's sources could name the wrong source. That is filed as GM-4.

**How, and why it is simpler than the design:**
- The expansion pass binds each operand of a grounded method call to a local, in order, unless it is already a local or a literal.
- The lowering reads each grounded operand's pointer from its local without taking a reference, and gathers its sources. That is sound because the ownership pass has seen the local, and the local is alive until the call consumes it.
- The same call is then lowered on plain values, through the lowering its kind already has, and the gathered sources are attached to the result.
- So no new IR node was needed, the ownership analysis is unchanged, and none of the dozen per-kind method lowerings changed.

**Decisions:**
- **The hook is a stack.** `corvid_grounded_sources_begin`, `_add` and `_attach` keep one frame per value under way, so a call made while another's sources are gathered, such as inside a lambda, does not disturb it. GR-1's field hook is now the one-source case of it, so there is one merge rule.
- **One rule, three readers.** `grounded_method_call` and `grounded_scalar` are asked by the expansion, the lowering and the native-ability scan, so they cannot disagree about which calls run natively.

**Found and fixed, older than this slice:** the expansion pass did not descend into `UnwrapGrounded`, the node a grounded `Bool` used as an `if` condition is wrapped in. Nothing under it was expanded, so a failing call there was refused natively and the new binding never ran for a method in a condition. It descends now, in the pass and in its companion list of positions, which a test holds together.

**Narrowed:** a grounded method call in a position the expansion does not hoist from (a `match` arm body, a lambda body) whose operand is not a local is refused at build time by name; bind the operand to a name first.

**Proof:**
- A native binary joins the result of a method chain on a grounded string, which fails without its attestation; a boolean method decides a branch; and a grounded argument grounds a plain receiver's result.
- A host reads the sources through the C handle: one source through a chain and a grounded argument, and two sources in operand order, receiver first.
- The runtime's merge test: order, least confidence, nesting, and the one-source field case.
- Native ability: a method on a grounded string is taken, one on a grounded number is refused by name.
