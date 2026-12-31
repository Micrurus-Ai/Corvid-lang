# A secret inside a `Conflict` is never shown

## What it is

`corvid check` refuses a record that holds a `Secret` wherever its text would leave the program. It did not look inside a `Conflict`, so it accepted `Conflict<Login>` as an action's input, a route's body or answer, a prompt's parameter and `main`'s. `corvid serve` then answered a request of the wrong shape with a `400` that repeated what was sent, the password with it.

The automated review of #1059 found the decoder's part of this.

## Where it was

Four walks go through the types inside a type. Each had its own list of wrappers to enter, and three left some out:

- the checker's (`checker/secrets.rs`) left out `Conflict`, `Response` and a model's outputs. A connector operation that returns `Response<Login>` was accepted too. So was `Conflict<Caller>` as an action's input.
- `holds_secret` (`secret_types.rs`), which decides whether a refusal may carry the value that was sent, entered no record inside a `Conflict`, `Stream`, `Page` and others.
- the decode plan's (`plan.rs`) left out the same ones.

## Decisions

- **One list of a type's parts.** `Type::parts` has no catch-all, so a new wrapper does not compile until it is placed. All four walks take their parts from it.
- **Two differences are kept, on purpose.** `mentions` does not enter a declared record, because it has no declarations. `holds_secret` and the decode plan do not enter `Upload<Pdf>`, whose type names a format and is no value the file holds.
- **What a decoder allocates stays its own list,** now written out in full, because it answers another question.
- **`corvid check` refuses more programs.** They were mistakes: a route that returned such a `Conflict` answered `500` each time there was a secret to write.

## What a request could do

- **A secret:** a wrong shape brought back what the sender had sent, to the sender. The server's log and traces did not hold it.
- **A caller:** nothing. No request could fill in a `Conflict<Caller>`, because a `Caller` has no JSON form and each attempt was a `400`.
- **A built server:** not affected. `corvid build` refused such a route or action.

## Tested

On Windows:

- New tests of the checker, `holds_secret`, the decoder and the decode plan. Each fails on the code before.
- By hand on `corvid serve`, before the change: 36 requests of nine shapes to two routes and an action, and ten attempts to send a caller.
- By hand with the change: `corvid check`, `corvid serve` and `corvid build --target=server` refuse such a program and name the field. On `corvid serve`, a `Conflict` without a secret is still taken, and a wrong shape of it is still refused with the value that was sent.
- The tests of the three crates changed. In the driver, its own tests and the 38 test files that use these types: 644 pass. Of the command's test files, the ten nearest to this, both servers among them: 81 pass.
- The workspace check, the corpus and the launch check.

## Not tested

- A `Conflict` without a secret on a built server, by hand.
- The other test files of the driver and the command, until the pull request's own run.
- Linux, until the pull request's own run.

## Found and not fixed here

- A program's own tool, or an imported Python function, can be declared to return a `Secret`. It compiles, every call fails because a `Secret` has no JSON form, and the trace of the failed call holds the text that came back.
