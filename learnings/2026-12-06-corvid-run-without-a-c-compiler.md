# 2026-12-06: `corvid run` without a C compiler, and two served files

**`corvid run` needs no toolchain.** A native binary is linked with a C compiler. On a machine without one, `corvid run` now runs your program on the interpreter and says so:

```text
↻ running via interpreter: no C compiler for a native build (Install one, for example `sudo apt install build-essential` on Debian or Ubuntu, or `sudo dnf install gcc` on Fedora.)
```

`corvid build` and `corvid run --target native` still need the compiler and say what to install. `corvid doctor` tells you whether you have one.

**A served program may import another served program.** A file with a `server` block declares `traces:`. If your app has two served entry points and one imports from the other, both keep their own declaration:

```corvid
# site.cor
traces: none
server site:
    ...

# admin.cor
import "./site" use Card, load_cards
traces: none
server admin:
    ...
```

Serving `admin.cor` follows `admin.cor`'s declaration only. A module with no `server` that declares `traces:` is still refused when imported, since nothing would ever read it.
