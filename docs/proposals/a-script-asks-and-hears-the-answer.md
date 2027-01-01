# A script asks a person, and hears the answer

**Status: proposed 2027-01-01.** Nothing here is built.

A person can give a script a grant that names an action at `confirm`: the script may ask, and the action runs only when the person says yes. The generated Python client cannot use such a grant. `POST /actions/<name>` answers `403 confirmation_required`, and the client raises it (readiness item 1001).

An assistant can ask, through `/mcp`. But neither can hear what came of it. The held call answers with the two paths the person decides at, and the action's answer goes to the person who confirms. Nothing tells the one who asked.

## What a program writes

```python
client = CorvidClient("https://board.example", grant=token)

try:
    tagged = client.tag_card(7, wait_for_person=600)
except CorvidNotConfirmed as no:
    print(no.status)   # declined, expired, revoked, or pending after 600 seconds
```

The call gives the action's own typed answer, as it does for an action the grant allows at once. A script does not have to know which of the two its grant says. Without `wait_for_person` the call is refused as it is today.

Only an action with an `assistants:` line has the argument, since no other can be in a grant.

## How it works

1. The client sends `POST /actions/<name>`. An action at `allow` answers, and nothing else happens.
2. On `403 confirmation_required` it asks through `/mcp`, as an assistant does, with the same input. Nothing new decides who may ask.
3. The held answer gains one field, `outcome`: `/__confirmations/<id>`.
4. The client reads `GET /__confirmations/<id>` until the call has ended or its time is up.

`GET /__confirmations/<id>` answers from what the person's history already keeps: the decision, and the action's answer once it ran.

| The call | Status | Body |
| --- | --- | --- |
| waits for the person, or runs | `202` | `{"status": "pending"}` or `{"status": "running"}` |
| ran and answered | `200` | `{"status": "done", "result": ...}` |
| returned its declared error | `200` | `{"status": "returned", "error": ...}` |
| did not run, or failed | `200` | `{"status": "declined"}`, `expired`, `revoked`, `refused` or `failed`, with the sentence the person was given |
| is unknown, or is not the caller's | `404` | `{"error": "unknown_confirmation"}` |

Every outcome is an answer to the question "what came of it", so each is `200`: the status line says whether the question could be answered.

## Who may read it

- The grant that asked, while it is live. Another grant of the same person gets `404`, the answer an unknown call gets.
- The person, signed in.

A grant that has ended reads nothing, as it can call nothing.

**What this newly tells the asker.** Under `confirm`, an asker today never sees the action's answer. With this it does, once the person has said yes. That is the meaning `allow` has, and the person named the action in the grant. But it is a change to what a yes gives away, so the page that asks says it: "It will see the answer." This must ship in the same release as the route, not after it.

## One implementation

The route's answer, and who may read it, go beside `hold` and `decide` in `corvid-runtime/src/assistant_confirmations.rs`. `corvid serve` and a built server both call it, as they do for deciding. The held call's ID has to outlive the decision for this: today the store drops it when the person decides.

## The three tiers

- **Backend.** One held call, one store, one rule for who may read it.
- **Interface.** The person's page already shows the request and its result. It gains the sentence above.
- **AI.** An assistant that can make a web request can read the same path. One that speaks only MCP cannot yet; a tool for it is a later slice.

## Alternatives

- **The client returns a "pending" value for the program to poll.** Every call would then have two kinds of answer, and the common script would write the same loop.
- **`/mcp` holds the request open until the person decides.** A connection open for 15 minutes is cut by many proxies, and a cut connection loses the answer.
- **The action's answer is sent to an address the script names.** A script on a laptop has no address, and a new place for answers to go is a new thing to secure.
- **Always wait, with no argument.** A script with a careful grant would hang for 15 minutes with nothing said. Waiting for a person is the program's choice.

## Slices

1. The runtime's reading of an outcome, the kept ID, and both servers' route, with one test that runs the same calls on both. (Desktop's and Mac's areas.)
2. The sentence on the page that asks. (With slice 1.)
3. The Python client's `wait_for_person`, tested against both servers. (pc.)

## Limits

- A script stopped while it waits loses its place: the person can still say yes, and the action runs. Asking again makes a second request. Keeping the place needs the held call to take a retry key, and is a later slice.
- The TypeScript client has no grants yet, so it has nothing to ask with.

## Stability

A new route and a new field. Nothing that works today is answered differently.
