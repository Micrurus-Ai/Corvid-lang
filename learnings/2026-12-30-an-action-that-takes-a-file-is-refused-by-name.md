# An action that takes a file is refused by name

An action whose input takes a file (`Upload<Format>`, or a record with a field of one) is not taken by either server yet: each reads an action's input as JSON or as a sent form's fields. `corvid build --target=server` refuses it by name:

```
action `scan`: its input `new` takes a file in `sheet`, and an action does not take a file on either server yet; a route that takes `body Upload<Format>` does
```

To take a file now, write a route:

```
@upload(max_bytes: 1048576, mime: "text/csv")
route POST "/scan" body Upload<Csv> -> json Int:
    return body.size()
```

The build's refusals say "serve it with `corvid serve`" only under what `corvid serve` runs.
