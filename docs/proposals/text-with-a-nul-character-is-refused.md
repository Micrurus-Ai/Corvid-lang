# Text with a NUL character is refused

**Status:** proposed 2026-12-30, waiting for the owner's written word. Nothing here is built. It changes which requests a correct program accepts, so [the stability promise](../stability.md) asks for that approval. Market readiness item 1161, found by three of the five AI testers of the third round.

## The problem

```corvid-fragment
table Job:
    key id: Int numbered
    problem: String where len_between(3, 200) and not_blank
```

A person or a script sends `"problem": "ab\u0000cd"`. The character with the number zero, called NUL, is valid in JSON and in a form (`ab%00cd`), and passes every rule the program declares.

- On PostgreSQL the request is answered `500`. PostgreSQL cannot hold a NUL in text at all. Whoever sends one makes a correct program fail, and its log fill with failures that are nobody's fault.
- On SQLite it is stored, and written into the page as it is. A program that later moves to PostgreSQL cannot bring that row along.

No keyboard types a NUL. It arrives from a broken script, a file read with the wrong encoding, or somebody looking for a weakness.

## The design

**A request whose text holds a NUL is refused like any other wrong input**, before the program runs: `400`, or the page drawn again for a form, with the field named.

> **What is wrong:** Write text without a NUL character (the character with the number 0).

It holds for every piece of text a request brings: a field of a JSON body or a form, a path or query parameter, an item of a list, a key and a value of a map, and what an assistant sends to an action. It holds on both databases and with none, so a program does not change its answers when it changes its database.

Nothing is written in the source. This is not a policy with several reasonable answers: one of the two databases Corvid supports cannot store the character, and nobody can see it.

### Where it goes

Both servers read a request through the same two shared readers, so each refusal is written once. A body, a form and an assistant's call go through `corvid_public_json::decode_every_refusal` and its companion for one parameter. A path or query value goes through `corvid_public_json::request_text`. Both use one check and one sentence. The contract and the schema an assistant is given say it too, so a generated client can refuse before it sends.

### What is left alone

- **Text already stored is still read.** The stability promise covers data written by earlier releases. Rows, traces and recorded answers do not go through these readers.
- **`Bytes`** may hold any byte.
- **Other control characters** are stored by both databases. Whether `not_blank` counts them as something to read is its own proposal ([#1611](https://github.com/Micrurus-Ai/Corvid-lang/pull/1611)).

## Alternatives

- **Take the NUL out and go on.** Text would be stored that nobody sent, and nothing would say so.
- **Refuse only on PostgreSQL.** A program tested on SQLite would answer differently once deployed.
- **Refuse when the row is saved.** Too late to name the field for the person, and a program that does not store the text would pass it on.
- **A rule the author writes, such as `no_nul`.** Every author would have to know of the character, and the programs that need the rule are those whose authors do not.

## Not covered

Text that does not come from a request, such as a model's answer or what a Python function returned, can still hold a NUL. Saving it to PostgreSQL still fails. A failure there should name the column and the cause; that is separate work, to be filed when this is built.

## How it will be proved

One program, on `corvid serve` and as a built server, on SQLite and on PostgreSQL, sent a NUL in a JSON field, a form field, a path parameter, a query parameter, an item of a list and a map's key. Each is refused with the field named, and none reaches the program. A row with a NUL, stored before, is still read. Before it is built, every example, recipe and reference application in the repository is run against it, as the stability page asks.

## For the owner

May requests whose text holds a NUL be refused? The recommendation is yes.
