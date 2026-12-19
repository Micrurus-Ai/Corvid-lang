# The list-method loop's machine code, read beside the helpers'

**What.** The roadmap's next step for the loop native code writes for `map`, `filter` and `fold` was to read its machine code beside the integer helpers' before changing anything. No code changed.

**Measured.** 2026-12-19, Apple M3, release build of the compiler. The program builds a list of 100,000 numbers. Then, 3,000 times, it maps the list with `n -> n * 2`, filters with `n -> n % 3 == 0`, and folds a sum. It was built once as it is (the integer helpers) and once with the loop forced, by a switch that existed only for the measurement and is not committed. Both give 1998000. Ten runs each, wall-clock:

| Build | Fastest | Slowest | Typical |
| --- | --- | --- | --- |
| Integer helpers | 0.73 s | 0.75 s | 0.74 s |
| Loop | 0.95 s | 1.07 s | 0.96 s |

About 1.3 times, as on 2026-12-18.

**Read** (`otool -tV` of the loop build's lifted `map`):
- The loop body is about 25 instructions per item.
- About 10 of them add to the result list. Its length, capacity and data pointer are reloaded from memory on every item, compared, the item stored, and the length stored back. The source list's data pointer is reloaded on every item too.
- The checked multiply is `mul`, `smulh`, `cmp`, `cset`, `uxtb`, `cbnz`. That is Cranelift's lowering of `smul_overflow` and the `brif` on its flag, not Corvid's code.
- The helper's map (`corvid_list_map_int`, built by clang) is 7 instructions plus the call to the lambda. It writes each answer over its own snapshot in place, so it never grows a second list.

**Decided.** The per-item arithmetic is not where the gap is; the second list is. The next step is on the roadmap: when `map`'s result has the list's own element type, and for `filter`, write into the loop's snapshot in place as the helpers do, then measure again. The helpers stay until the loop matches them.

**Tested.** Both builds give the same answer. No code changed, so no test ran.

**Not tested.** Linux, x86-64, and lists of other sizes.
