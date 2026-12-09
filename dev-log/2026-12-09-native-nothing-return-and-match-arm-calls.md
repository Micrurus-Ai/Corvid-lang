### Four native failures found by the workspace snapshot's parity tests

**Found.** The owner asked for what was in the old `corvid/local-workspace-2026-11-21` snapshot and not on `main` to be brought over. Thirteen of its native parity programs had no equivalent on `main`. Run unchanged, seven failed: the native code they were written against had been rebuilt on `main` another way, and the tests were left behind with the old code. `corvid run` chose the native binary for five of them, so a user would have hit each of these.

**1. A `-> Nothing` agent that ends without `return` crashed.**

```corvid
agent add(numbers: List<Int>, n: Int) -> Nothing:
    numbers.append(n)
```

Native code put a trap at the end of every agent body, on the assumption that a body always returns. For `-> Nothing` that is not true, and the compiled binary died with an illegal instruction and no message. The end of such a body now returns.

**2. A `match` arm that passes what it bound to a callee freed it twice.**

```corvid
return match input:
    Err(reason) -> echo(reason)
    _ -> echo("ok")
```

Every argument to an agent call hands the callee a reference. Outside a `match` arm the ownership pass reserves it; inside an arm a read takes its own. One path in the call lowering, for a callee that passes its parameter through, read the name without taking one, so the callee returned a reference nobody held, and the value was released twice. The interpreter was always right. That path is no longer used inside an arm.

**3. `[] + items` failed to build natively.** The checker left the empty list with no element type, and native code stopped on it with "encountered `Unknown` type at codegen"; `corvid run` failed instead of running the program. An empty list beside a list now takes that list's type, as `xs: List<Int> = []` takes its annotation's.

**4. A `match` arm with `Float` arithmetic was refused natively.** `Err(scale) -> scale * 2.0` ran on the interpreter only. The list of arm shapes native code compiles allowed `Int` with `Int`; it now allows `Int` and `Float` in any combination, which the ordinary operator lowering already handles.

**Proof.** The thirteen programs are `tests/parity/evaluation_order.rs`: each runs on the interpreter and as a native binary, must answer the same, and must free everything it allocated. Before the fixes 6 passed; after, all 13. The checker rule has its own test, `an_empty_list_beside_a_list_takes_its_type`.

**How the double release was found.** The allocation counters showed no retain on the failing path and the program was correct with the ownership pass off, which put the fault in the meeting of that pass and the call lowering. A dump of the pass's output for three small programs showed the convention (the caller always supplies the reference), and the one path that skipped it.

**Not checked.** Windows and macOS native builds (CI). A `-> Nothing` agent in a library build (`cdylib`), which has its own return path.

**Filed.** The trap at the end of a body that does return a value is labelled as an integer overflow; it is unreachable for a checked program but would mislead if ever reached.
