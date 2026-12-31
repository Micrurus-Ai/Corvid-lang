# A record can have any name in the TypeScript client

## What it is

Item 1003. A record named as something `api.ts` or `types.ts` uses gave a client that did not compile. The item named `Page` and `Api`. A client was written and type-checked for 22 names: 14 failed, among them `Promise`, `Array` and `Record`, which are TypeScript's own, and `string`, which TypeScript does not let a record have. `ApprovalPending` and `File` failed only beside an approval or an upload, by reading the code.

## Decisions

- **The record keeps its name, and the client steps aside.** `api.ts` imports a record that clashes as `Page$`. No Corvid name holds a `$`, so this meets nothing, and an app never sees it.
- **Not the other way round.** The item suggested importing the client's own names under other names. That leaves `Api`, which apps import, and `Promise`, which is not imported at all.
- **`types.ts` declares the record, so there TypeScript's own type steps aside:** `globalThis.Array` and `globalThis.Record`, only in a program that declares such a record.
- **A word TypeScript refuses gets an underscore,** as a parameter does, and a name it takes is never changed. The first version reused the list for parameters, and would have renamed a record `arguments`, which compiled before. An automated review found it. The list is now what the compiler refuses. I tried 79 words, each as an interface, a type and a namespace, in TypeScript 5.9 and 7.1. They differ on four, for a namespace alone: `infer`, `keyof`, `readonly` and `unique`. Those are renamed, as 5.9 needs.

## Found on the way

- A record with a `Page<T>` field never compiled: `types.ts` did not import `Page`. Fixed.
- `api.ts` imported a model's outputs as `{ pair.Outputs }`, which is no TypeScript. It imports the namespace, `{ pair }`. Fixed.
- **Not fixed:** the starter from `corvid generate frontend` sends each field of a form as text, or as a number. An action that takes a list, a map or a nested record gives a starter that does not compile. Filed for the readiness list.

## Tested

On Windows:

- `scripts/verify_react_package.py`, which CI runs, compiles the client of an app with records of these names (`sdk/typescript/client/test/record_names.cor`), with a caller that imports them, an approval and an upload, and compares what two calls with them send.
- The 22 names, a `Page<T>` field and an upload beside a record named `File`, each in an app of its own, before and after.
- `corvid-abi`, with mypy and pyright, and the command's tests that use a generated client.

## Not tested

- Linux, until the pull request's own run.
- A model's outputs in a compiled client. A unit test holds the import.
- A record named as a generated protocol type, such as `ShippingSubmitStatus`, or beside a live page's subscription.
