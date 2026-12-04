# 2026-12-04: methods on grounded values in a native binary

`corvid build` now compiles a built-in method called on a grounded string, record or list, and the result keeps its sources in the binary, as it does on the interpreter:

```corvid
shouted = row.text.trim().to_upper()      # native too, still naming its row
```

One case still runs on the interpreter only: a method on a grounded number or boolean, such as `count.to_string()` on a `Grounded<Int>`. `corvid build` refuses it by name. Call the method on the text instead, or run the program with `corvid run`.

Inside a `match` arm or a lambda, bind a grounded value to a name before calling a method on it if `corvid build` asks you to.
