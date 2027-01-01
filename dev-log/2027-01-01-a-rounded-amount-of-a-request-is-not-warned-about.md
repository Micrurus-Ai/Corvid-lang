# A rounded amount of a request is not warned about

`W0501` tells an author to round an amount to its currency's own places, and then warned about that very line in a route that reads the currency from its `query`. An AI tester of the fourth round found it.

The checker follows an amount to its currency by the currency's name, and only for a name that holds one value for the whole body. Parameters and assigned names were recorded as such, and what a route reads from its request (`path`, `query`, `body`, `actor`) was not. It is now, by the locals the resolver gave them: a loop variable with the same name, such as `for body in body.items`, holds another value on each pass and is not one of them.

**Tested.** On Linux: the line in a route's `query` and in its `body`; an amount not rounded, and one rounded to another field's currency, which are still warned about; a loop variable named `body`; the checker's own tests. **Not tested:** the full suite, which CI runs.
