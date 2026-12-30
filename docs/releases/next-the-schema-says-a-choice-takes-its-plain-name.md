# The published schema says a choice takes its plain name

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

A choice whose options carry no data is read from its option's name, `"Summer"`, as well as from the object `{"variant": "Summer"}`. A server has read both since 0.2.3. The schema it published did not say so: `GET /openapi.json` and an assistant's tool described the object alone.

Now the schema of a request says what a server reads, the name first:

```json
{"oneOf": [
  {"type": "string", "enum": ["Spring", "Summer"]},
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Spring"}}},
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Summer"}}}
]}
```

(The objects are shortened here; each also describes `tag`, `type` and `fields`, as before.)

The schema of an answer is unchanged: the object, which is what a server writes.

Because the two differ, such a choice has two entries under `components/schemas`, and so has each type that holds one:

| Entry | Says | Used by |
| --- | --- | --- |
| `Season`, `Trip` | what an answer writes; the same content as before | a reply |
| `Season.request`, `Trip.request` | what a request may send; new | a request body, a query, a path segment, an action's input |

A type that holds no such choice has one entry, as before. A choice with an option that carries data is unchanged: it is the object, in a request and in an answer.

An assistant's tool shows each type once, as a request sends it, under the type's own name in `$defs`. A plain choice there now begins with the list of names.

## What did not change

Nothing a server reads, and nothing it answers. A request that was accepted is accepted, and a reply has the bytes it had. The application contract (`/.well-known/corvid`, `corvid contract app`) and the generated clients are unchanged.

## If your code reads the document

[What may change](../stability.md) says output meant for programs keeps its field names, and that fields may be added. Every entry that was published keeps its name and its content. New entries are added.

One value is different. The `$ref` of a request that takes a type holding a plain choice now ends in `.request`: `#/components/schemas/Trip.request`, where it was `#/components/schemas/Trip`. A tool that follows the reference, as OpenAPI tools do, reads a schema that allows everything the old one allowed, and the name as well. A tool that took the text after the last `/` as the type's name should take off `.request`.

## What is still to come

A reply still writes the object for a plain choice. Writing the name there too is planned ([a plain choice is its name in JSON](../proposals/a-plain-choice-is-its-name-in-json.md)); when it is built the schema of an answer will change with it, under its own heading.
