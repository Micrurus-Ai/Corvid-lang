# A built program reads its arguments as `corvid run` does

An entry agent's parameters are the program's command-line arguments:

```corvid-fragment
agent main(name: String, copies: Int, price: Decimal) -> String:
    return name + " x" + copies.to_string() + " at " + price.to_string()
```

```console
$ corvid run main.cor Bo 3 12.50
Bo x3 at 12.50
```

A program `corvid build` makes now reads them exactly as `corvid run` does, on either engine. It takes any type a path segment or a query field takes (`Decimal`, `Duration`, `Instant`, a plain choice and the rest, not only `Int`, `Float`, `Bool` and `String`), and refuses a wrong one in the same words, exiting 1:

```console
$ ./target/bin/main Bo
error: agent `main` takes 3 arguments, `name`, `copies`, `price`, and 1 was given
$ ./target/bin/main Bo three 12.50
error: argument `copies` of agent `main` cannot be `three`: Write a whole number.
```

A `Bool` argument is `true` or `false`. A built program used to accept `1` and `TRUE` too, and exited 2 for a wrong count.
