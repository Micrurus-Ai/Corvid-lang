# A built program's `main` can return a record from another file

A program whose `main` returns a record or choice declared in an imported file now builds and prints the same line as `corvid run` on the interpreter:

```corvid
import "./items" as items

agent main() -> items.Item:
    return items.Item("pen", 3)
```

prints `{"count":3,"name":"pen"}` on both engines. Before, `corvid build` refused it and asked for a copy of the record in the root file.
