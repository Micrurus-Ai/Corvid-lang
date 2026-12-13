# A plain choice is its name in JSON

Status: proposed 2026-12-13. Nothing here is built. Market readiness item 120.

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
