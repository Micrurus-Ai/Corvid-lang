# A refused entry says which part of the request its value was sent in

The first piece of slice 2 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md). Market readiness item 225, part done.

**For the 0.2.7 release notes:** every entry of a refusal's `refused` list has a new key, `in`, whose value is `path`, `query` or `body`. A key is added; none is removed or renamed.

## Why

A route can read a path, a query and a body in one request. A caller told that `id` was refused could not tell which `id`. The proposal's answer is one key on the entry, named as OpenAPI names the same thing.

## The decision

- **The key is `in`, and its values are `path`, `query` and `body`.** The proposal's words, section (a) and the table of (c). A form is a body.
- **It is written in one place**, `Refused::entry` in `corvid-public-json`, from the `Sent` every refused value already carries. `corvid serve` and a built server both write an entry there, so both gain the key from the one change, and neither server's own code changes.
- **`Sent` has eight values and `in` has three.** `Sent::part()` is the one mapping: a route's form, an action's JSON, one of an action's several parameters and an action's form are all `body`.
- **A flag of `corvid act` is `body`.** A flag is an action's input, which travels as the body of the call when `corvid act` sends it to a server. `corvid act` prints its entries and does not show the key.

## What is still to come in slice 2

`label`, `value` and `missing` on an entry, a `refused` list on the few whole-request refusals that have none, and one shared reading of a record from text. Item 225 stays open.
