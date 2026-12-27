# An undeclared alias in a type is reported once

A type written with an alias the file never imports is now reported once:

```corvid
import "std:ui" as ui

calc total(a: other.Amount) -> Int:
    return 0
```

gives one error, "no import alias `other` in scope; check the `import` statements at the top of the file" (E0304). Before, it also gave "undefined name `other`" (E0301) at the same place.

The same holds for a file with no imports at all. There the error used to be "undefined name `other`" beside "`other.Amount` names something in an imported module, but this file was checked alone" (E0303), which was wrong: the file imports nothing, so reading its imports would not help. Now it is E0304 alone.

E0303 is kept for what it means: the type checker was called on a file by itself, and the alias is one the file does import.

A name that is undefined for its own reason, such as `return nowhere`, still gets "undefined name `nowhere`" (E0301).
