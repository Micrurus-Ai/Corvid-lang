# A plain choice is its name in JSON

Status: proposed 2026-12-13. Market readiness item 120. Built so far: a plain choice is read from its name (slice 1, #563), and the published schema of a request says so ([What the published schema says](#what-the-published-schema-says), item 713). What Corvid writes is still the object (slices 2 to 5).

## What is wrong

A choice whose options carry no data is the commonest type in an application after text and numbers: a card's column, a ticket's priority, an order's state.

```corvid-fragment
choice Column:
    Planned
    InProgress
    Done
```

Over JSON, Corvid writes a value of it as a four-field object, and requires the same object back:

```json
{"column": {"fields": [], "tag": "variant", "type": "Column", "variant": "Planned"}}
```

Every other language and every API a caller has used writes this as `"Planned"`. The cost is not only looks:

- **An assistant guesses wrong.** In the measure's pilot (2026-12-12) a model was asked to move a card to Done and sent `"to": "Done"`, then `"to": "{\"variant\":\"Done\"}"` as text. It was refused each time and gave up. It succeeded only once the tool's schema showed it the object's shape, and it still had to learn a shape that exists nowhere else.
- **A person writing a request guesses wrong** the same way: `curl -d '{"to": "Done"}'` is refused with `expected Column, found a string`.
- **Every reply is four times longer than it needs to be** for these fields. The board's list of six cards is mostly the word `variant`.
- **A client in another language has to unwrap it.** The generated TypeScript type for `Column` is an object with a `variant` field where a developer expects `"Planned" | "InProgress" | "Done"`.

The form was designed for choices whose options carry data, where an object is needed. Plain choices inherited it.

## The design

**A choice whose options all carry no data is written as the option's name, a JSON string.**

```json
{"column": "Planned"}
```

That is the whole rule. It holds everywhere a value crosses out of or into a Corvid program as JSON:

| Where | Today | After |
|---|---|---|
| A route's or an action's reply | the object | `"Planned"` |
| A request body, an action's input, a tool call's arguments | the object required | `"Planned"`; the object is still accepted |
| OpenAPI and a tool's input schema | `oneOf` of three objects | `{"type": "string", "enum": ["Planned", "InProgress", "Done"]}` |
| The generated TypeScript, Python, Swift and Kotlin clients | an object type | the language's own enumeration of strings |
| What a prompt asks a model to answer with | the object | the name |
| A recorded answer in `answers/*.jsonl` | the object | the name; the object is still read |

**A choice with any option that carries data is unchanged**: every value of it is the tagged object, including its options without data. A type has one JSON form, not two depending on the value.

**What a program accepts is wider than what it writes.** A plain choice is read from the name or from the old object. Nothing that sends the old form breaks. Only what Corvid writes changes.

## What does not change

- **How a choice is stored in a table.** A column's stored form is the database's business, not the wire's, and queries compare against it. Changing it needs a migration for every existing database and is not needed to fix what a caller sees. It stays as it is, and the reference says the stored form is not the wire form.
- **Choices with data.** `Result`, `Option` and any choice with a payload keep their forms.
- **Corvid source.** Nothing in the language changes.

## Who is affected

A reader of Corvid's JSON that expects the object for a plain choice: a hand-written client, or a generated client from before this change. After it, they receive a string.

- `corvid contract app --diff` reports the change for each plain choice in a reply as breaking for readers, as it does any changed result type.
- The generated clients are regenerated and read the new form.
- This is done before launch, while the number of outside readers is close to none. After launch it would be a breaking change to every application's API.

## Alternatives considered

- **Accept the name on input, keep writing the object.** Fixes the assistant's and the person's guess, and nothing else: replies stay four times longer and clients still unwrap. It is the first slice below, because it is additive and safe, and not the end.
- **Write the name for an option without data in any choice**, with data-carrying options as objects. A reader then meets two shapes for one type and must test which it has. One type, one shape.
- **A setting per application for which form to write.** Two wire formats to test, document and generate clients for, and every application has to choose. The source would be declaring an encoding, not a behaviour.
- **Leave it, and rely on the schema.** The schema does describe the object, and a model that reads it complies. A person does not read a schema before writing `curl`, and the replies are still long.

## Across the tiers

- **Backend:** one definition of the choice gives one JSON form to routes, actions and clients.
- **Interface:** a form's select already posts the option's name; the JSON body now takes the same thing, so the two inputs to an action agree.
- **Assistant:** a tool's schema for a plain choice becomes an enumeration of strings, which is the shape models are best at filling. The measure's pilot failure cannot happen: `"Done"` is correct.
- **Measured:** the board's `list_cards` reply shrinks; the before and after sizes go in the dev-log. The measure of actions against screenshots is run again afterwards, since the actions arm's token count falls.

## Slices

1. **Read the name.** A plain choice is accepted as its name wherever JSON comes in (request bodies, action inputs, tool calls, recorded answers). Additive. A test sends `"Done"` where today's test sends the object, and both are accepted.
2. **Write the name**, and describe it: replies, the contract's schema, OpenAPI, and a tool's input schema as a string enumeration. The contract diff reports it. The generated function and error references are regenerated.
3. **The clients**: TypeScript, then Python, Swift and Kotlin, each generating its own string enumeration and reading the name.
4. **Models**: what a prompt asks for and the strict-output schema sent to a provider use the name; a recorded answer in either form is read. The live-provider test covers a plain choice.
5. **The measure again**, with the results beside the first.

## Not in scope

The stored form of a choice in a table. The JSON form of choices with data. A setting to choose the form.

## What the published schema says

Added 2026-12-29, market readiness item 713. This is a step between slices 1 and 2: it changes what is published, and nothing a server reads or writes.

### What was wrong

After slice 1 a server reads a plain choice from its name. The published description did not follow. `GET /openapi.json` still gave `Season` as the object alone, for requests and answers alike, and an assistant's tool was shown the same. So a client written from the schema never learned the short form, and a client written by trying it sent what the schema forbids.

```corvid-fragment
choice Season:
    Spring
    Summer

type Trip:
    season: Season
    days: Int

route POST "/trips" body Trip -> json Trip:
    return body
```

### The decision

**A request's schema says what the server reads. An answer's schema says what the server writes.** For a plain choice the two differ today, so it has two descriptions.

A request may send the option's name, written first because it is the common form, or the object for any option:

```json
{"oneOf": [
  {"type": "string", "enum": ["Spring", "Summer"]},
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Spring"}, "…": "…"}},
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Summer"}, "…": "…"}}
]}
```

An answer is the object, as it was:

```json
{"oneOf": [
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Spring"}, "…": "…"}},
  {"type": "object", "required": ["variant"], "properties": {"variant": {"const": "Summer"}, "…": "…"}}
]}
```

A choice with any option that carries data has the one form, the object, in both. Nothing about it changes.

### How far the two descriptions spread

OpenAPI names each type once, under `components/schemas`, and a record refers to its fields' types by name. So when `Season` has two descriptions, `Trip` has two as well: one whose `season` refers to what a request may send, and one whose `season` refers to what an answer writes.

- `Season` and `Trip` keep their names and their content. They are what an answer writes. Nothing that read them before reads anything different.
- `Season.request` and `Trip.request` are new. A request body, a query, a path segment and an action's input refer to them.
- A type that holds no plain choice, however deep, has one description, used by both. The split goes no further than it must.
- The split follows what a type holds, not where it is used. A type that holds a plain choice and is only ever answered still has a `.request` entry, which nothing refers to.

A Corvid type's name holds no `.`, so `Trip.request` can never be a type someone declared. OpenAPI allows a `.` in a component's name, and documents written from languages with namespaces are full of them.

### An assistant's tool

A tool's input is all sent. So in a tool's schema each type is described once, as a request sends it, under the type's own name in `$defs`: `Season`, not `Season.request`. A model reading the tool sees `{"type": "string", "enum": ["Spring", "Summer"]}` first, which is the shape the pilot's model guessed and was refused for.

### One source

The decoder (`corvid-public-json`, `decode.rs`) decides what is read. The description of a sum type is written beside it, in `schema.rs`: `sum` for what an answer writes, `sum_sent` for what a request may send. OpenAPI and the assistant's tool list both call them. Which types are described twice is found by comparing the two descriptions, not by a second rule about which choices are plain.

A test holds the description to the decoder (`decode/schema_agrees.rs`). For a plain choice, a plain choice of one option, a choice with one option that carries data and a choice whose every option does, it makes several hundred values by rule: each option's name and near misses as text, and every object made by leaving out, getting right or getting wrong each of the four keys. Each value must be allowed by the request's schema exactly when the decoder reads it. What the encoder writes must be allowed by the answer's schema, and the name alone must not be. A second test starts a server and does the same through HTTP.

### Alternatives considered

- **One schema that allows both forms, for requests and answers.** Shorter, and no second name. But an answer's schema would then say an answer may be the name, which no server writes: a client generated from it handles a case it never meets, and a reader cannot tell which form to expect. A published schema is a claim, and that one would not be true.
- **`readOnly` and `writeOnly`.** OpenAPI's own words for this, but they mark a property of an object, not one alternative of a `oneOf`, and tools read them that way.
- **Write the request's form inline wherever it is used**, with no second component. A record is a component too, so every record holding a choice would have to be written inline in every request that takes it.
- **`TripRequest`, with no `.`.** It can collide with a type the program declares.
- **Wait for slice 2**, which changes what an answer writes to the name. Until then the schema would go on leaving out what the server reads, and after it the two descriptions still differ: a request may send the object, and an answer never does.

### Across the tiers

- **Backend:** the one decoder decides, and the description is written beside it and held to it by a test. A route, an action and `T.from_json` read the same forms.
- **Interface:** a generated form sends the option's name. The schema published for the form's media type now allows what the form sends; before, it forbade it.
- **Assistant:** a tool's schema gives the name first. An assistant that reads the schema sends what a person would write.

### What may change, for a reader of the document

Under [what may change](../stability.md), output meant for programs keeps its field names, and fields may be added. Every component that was published keeps its name and its content, and new ones are added. One value changes: the `$ref` of a request that takes a type holding a plain choice now names `<Type>.request`. A tool that follows references, as every OpenAPI tool does, reads a schema that allows everything the old one allowed and the name as well. A tool that read the `$ref`'s text as the type's name must take off `.request`. The release note says so. Nothing a correct program computes, reads or answers changes.

### When slice 2 is built

Slice 2 changes what an answer writes for a plain choice to the name. Then the answer's description (`sum`) becomes the list of names alone, and the request's keeps the object after the name for as long as the object is read. The table at the top of this proposal says the schema becomes the list of names; for a request that is the first alternative, not the only one, until reading the object is retired.

### Not done here

- The schema published for a query or a form still lists the object after the name. Text cannot carry an object, so only the name can be sent there.
- The description of the object does not forbid a key the reader refuses (`additionalProperties`). A request with an unknown key in the object passes the schema and is refused by the server.
- An answer's description marks `tag`, `type` and an empty `fields` as optional, though every answer writes all four.

Each is reported with this change, to be put on the readiness list.
