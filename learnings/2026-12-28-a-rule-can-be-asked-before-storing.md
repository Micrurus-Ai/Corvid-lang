# A rule can be asked before storing

A field's rule can be asked before a value is stored: `Person.name.check(value)` is `Ok(value)` when the rule takes it and `Err(refused)` when it does not. `Refused` is a built-in record with the `field`, the `rule` as written, the `message` a person reads and the value `found`.

An action that returns the refusal (`-> Result<Person, Refused>`, with `?`) answers its caller `400` in the shape a refused input has, and a posted form comes back with the sentence beside the field. Return `List<Refused>` to refuse several fields at once.

A value nobody asked about still stops the request with `500` and stores nothing; the server's log now names the line to write.

It runs on `corvid run --target interp` and `corvid serve`. A native build refuses a program that asks a rule, by name, until it is built there.
