# A field written by its name alone is owned

Found by the automated review on #895, never answered until now. A record built with a field written by its name alone, `Card { title }`, was lowered with that field's type unknown. Native code's ownership pass skips a value of unknown type, so text put in a record that way was not held for the record, and could be released while the record still pointed at it.

## Confirmed

A parity test builds `Card { title, count }` from text made at run time, in `main` and in an agent that also reads the name again afterwards. Before the change, the built binary stopped with "the cycle collector found a reference to ... which is not a live value, inside a `Card_0` value". The interpreter gave `pen pen!pen! pen 5`.

## What changed

- The checker typed the shorthand read but did not record its type at the field's name, where every other read records its type. It now does.
- Lowering gives the field that type instead of `Type::Unknown`, so ownership holds the value as it holds `title: title`.

## Tested

On macOS:
- The new parity test fails before the change and passes after; it compares the interpreter's answer with a built binary's and counts what is left unreleased.
- The whole parity suite, the checker's, the IR's and the VM's tests, and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs.
