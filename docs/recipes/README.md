# Recipes

Small patterns you can paste and change. Every `corvid` block on this page is compiled by the test that guards the book, so each one works as written.

For a longer worked example, see the [personal executive agent](personal-executive-agent.md).

## Answer a question from sources, with citations

A value that came from a source is `Grounded<T>`. A prompt that `cites` its inputs strictly returns a grounded answer, and the compiler refuses a path that would lose where the answer came from.

```corvid
effect retrieval:
    data: grounded

effect llm_call:
    cost: $0.02

tool retrieve(query: String) -> List<Grounded<String>> uses retrieval

prompt summarise(doc: Grounded<String>) -> Grounded<String> uses llm_call:
    cites doc strictly
    "Summarise: {doc}"

prompt answer(question: String, notes: List<Grounded<String>>) -> Grounded<String> uses llm_call:
    cites notes strictly
    "Answer {question} from these notes: {notes}"

agent ask(question: String) -> Grounded<String>:
    docs = retrieve(question)
    notes: List<Grounded<String>> = []
    for doc in docs:
        notes = notes + [summarise(doc)]
    return answer(question, notes)
```

`retrieve` is a tool: you supply how documents are found. More in [Grounded](../book/09-grounded.md).

## Get a typed decision from a model

Ask for a record and you get a record. A reply that is not one is refused, never passed on as text to parse.

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

type Decision:
    refund: Bool
    reason: String

prompt decide(ticket: String) -> Decision uses llm_call:
    "Given this support ticket: {ticket} — decide whether to refund. Reply as JSON with fields refund and reason."

agent triage(ticket: String) -> String:
    decision = decide(ticket)
    if decision.refund:
        return "Refund: " + decision.reason
    return "No refund: " + decision.reason
```

More in [Prompts](../book/11-prompts.md).

## Put a dangerous tool behind approval

A tool marked `dangerous` cannot be called without an `approve` of the same arguments before it. Remove the `approve` line and the program does not compile.

```corvid
type SendRequest:
    to: String
    body: String

type SendReceipt:
    delivered: Bool

effect send_external:
    cost: $0.0
    trust: human_required
    data: external

tool send_message(request: SendRequest) -> SendReceipt dangerous uses send_external

agent send(request: SendRequest) -> SendReceipt uses send_external:
    approve SendMessage(request)
    return send_message(request)
```

To make a served route wait for a person to approve, with a page for the approver, follow [A person approves it](../book/08-approve.md#a-person-approves-it-approval-on-a-route).

## Hold a value to a rule of your own

A `calc` that returns `Bool` can be a field's rule. Every value of the field satisfies it, whether it was built in code or arrived in a request, and a refused value gets your message.

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    pairs: Int where between(1, 99)

agent label(sku: String, pairs: Int) -> String:
    order = Order(sku, pairs)
    return order.sku + " x " + order.pairs.to_string()
```

## Store rows without losing someone else's change

A write that cannot happen is a value. `save` writes only if the row is still as you read it, and tells you when it is not.

```corvid
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key shelf: Int
    owner: String
    title: String where len_between(1, 80)

agent rename(shelf: Int, title: String) -> String:
    return match Shelf.get(shelf):
        None -> "there is no such shelf"
        Some(found) -> store(Shelf { title: title, ..found })

agent store(renamed: Shelf) -> String:
    return match Shelf.save(renamed):
        Ok(saved) -> "saved revision " + saved.revision.to_string()
        Err(Changed(current)) -> "someone else changed the shelf first"
        Err(Deleted) -> "the shelf was removed"
```

Create the table with `corvid migrate plan` and `corvid migrate up`. More in [Tables](../book/20-tables.md).
