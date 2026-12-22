# `map.to_json()` runs in a built program

`corvid build` refused a program that called `to_json()` on a map held on its own, with "map method requires the interpreter", though it wrote the same map inside a record. It now writes the map as `corvid run` does, keys in order. Every builtin method on the common value types (numbers, text, bytes, time, currency, locale, and lists, maps, options and results of them) now compiles in a built program. A test checks each one, so a builtin that does not compile natively cannot be added without being listed.
