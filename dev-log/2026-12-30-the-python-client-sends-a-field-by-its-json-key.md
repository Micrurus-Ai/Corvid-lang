# The Python client sends a field by its JSON key

## What it is

Both servers read a form's and a query's field by its JSON key since #1618, and still read its Corvid name. OpenAPI and the TypeScript client say the key. The generated Python client sent the Corvid name; it now sends the key.

## Decisions

- **The JSON encoder says what a field is called.** The client's form and query text is made from `to_json`, which already names each field by its key. Before, it read the field list itself, and that second reading is where the two names parted.
- **It sends the key alone.** A server refuses a form that has both names, so sending both to suit an older server would break the newer one.

## Found on the way

A new client can lose a value without a word. An app on a `corvid serve` from before #1618 ignores an optional query field sent by its key. The client cannot see this in the answer. The release note says to update the app before its clients.

## Tested

On Windows:

- `a_python_client_sends_a_field_by_its_json_key.rs`: a generated client against `corvid serve` and a built server, with a key that is not a Python name, a choice, a field left empty, a camel-case query, and two fields whose keys are each other's names. Those two came back swapped before the change, and as they were sent after it.
- Requests by hand, under each name, to `corvid serve` and a built server made from the commit before #1618.
- The tests of `corvid-abi`, with mypy and pyright on the generated client; the client's other tests against a server; the workspace check; the launch check.
- With #1619 on `main`, which makes a form refuse a field nobody declared: this test and three others of the generated Python client against a server.

On Linux: the pull request's full run, before #1619 was merged in.

## Not tested

- Linux together with #1619, until the pull request's next run.
- Any older release's published download. The older servers were built from source.
