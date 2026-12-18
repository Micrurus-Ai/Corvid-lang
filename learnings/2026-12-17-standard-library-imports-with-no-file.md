# A program with no file can import the standard library

2026-12-17

The compiler's library functions that take a program as a string, with no file (`compile`, `compile_with_config`, `compile_to_ir`, `compile_to_ir_with_config`), now read what the program imports. A `std:` import names the standard library bundled with the compiler, so it needs no file:

```corvid
import "std:ui" as ui

agent greeting(name: String) -> ui.View:
    return ui.text(name)
```

This compiles. It used to be refused with "qualified type `ui.View` requires cross-file resolution, which is not yet implemented".

A relative import is found from the folder of the program's file, so with no file it is refused, by name:

```text
[E0343] error: import `./helpers` is found from the folder of the program's file, and this source was compiled with no file
  help: compile the program from its file, as `corvid check app.cor` does, so `./helpers` is read from beside it; a `std:` import needs no file
```

A package import (`corvid://...`) and an imported model file are refused the same way, since both are found from the program's folder.

When the type checker is called on one file by itself, without the modules it imports, a name such as `ui.View` now says that: "`ui.View` names something in an imported module, but this file was checked alone, without the modules it imports" (E0303). It no longer says imports are not implemented.
