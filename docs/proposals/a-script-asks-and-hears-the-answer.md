# A script asks a person, and hears the answer

**Status: decided 2027-01-01, to be built after the launch.** Nothing here is built. The owner chose what the asker hears after a person's yes: what became of the call, and the answer only where the action's author declares it ("What a yes gives away", below).

A person can give a script a grant that names an action at `confirm`: the script may ask, and the action runs only when the person says yes. The generated Python client cannot use such a grant. `POST /actions/<name>` answers `403 confirmation_required`, and the client raises it (readiness item 1001).

An assistant can ask, through `/mcp`. But neither can hear what came of it. The held call answers with the two paths the person decides at, and the action's answer goes to the person who confirms. Nothing tells the one who asked.

## What a program writes

```python
client = CorvidClient("https://board.example", grant=token)

try:
    tagged = client.tag_card(7, wait_for_person=600)
except CorvidNotConfirmed as no:
    print(no.status)   # declined, expired, or pending after 600 seconds
```

The call gives the action's own typed answer, as it does for an action the grant allows at once, when the action's author has declared that the asker sees it. For any other action, a call that a person confirmed raises `CorvidAnswerNotShown` once the action has run. Without `wait_for_person` the call is refused as it is today.

Only an action with an `assistants:` line has the argument, since no other can be in a grant.

## How it works

1. The client sends `POST /actions/<name>`. An action at `allow` answers, and nothing else happens.
2. On `403 confirmation_required` it asks through `/mcp`, as an assistant does, with the same input. Nothing new decides who may ask.
3. The held answer gains one field, `outcome`: `/__confirmations/<id>`.
4. The client reads `GET /__confirmations/<id>` every 2 seconds until the call has ended or its time is up.

`GET /__confirmations/<id>` answers from what the person's history already keeps: the decision, and the action's answer once it ran.

| The call | Status | Body |
| --- | --- | --- |
| waits for the person, or runs | `202` | `{"status": "pending"}` or `{"status": "running"}` |
| was confirmed, and waits for a reviewer's approval | `202` | `{"status": "approval_required"}` |
| ran and answered | `200` | `{"status": "done", "result": ...}` |
| returned its declared error | `200` | `{"status": "returned", "error": ...}` |
| did not run, or failed | `200` | `{"status": "declined"}`, `expired`, `refused` or `failed`, with the sentence the person was given |
| is unknown, or is not the caller's | `404` | `{"error": "unknown_confirmation"}` |

`result`, `error` and the sentence are there only when the action declares that the asker sees the answer. Otherwise the body is the status alone.

Every outcome is an answer to the question "what came of it", so each is `200`: the status line says whether the question could be answered.

## Who may read it

Only the grant that asked, while it is live. Everyone else gets `404`, the answer an unknown call gets:

- another grant of the same person;
- a call asked with no grant, in the person's own session. Whoever holds that session already reads the call and its answer at `/__activity`;
- a grant that has ended. It can call nothing, so it reads nothing, and never learns that it was revoked from here.

## What a yes gives away

Under `confirm`, an asker today hears nothing after it has asked. What it should hear is a privacy choice with more than one reasonable answer, so the owner was asked. There were three ways to go:

- **The author says which (chosen).** An action's author can declare in source that the asker sees the answer. An action that declares nothing tells the asker only what became of the call: `done`, `returned`, `declined`, `expired`, `refused` or `failed`, with no result, no error value and no sentence, since each of those can carry what the action read.
- **The decision only, for every action.** It gives away the least, and a script that asked for a number still cannot have it.
- **The answer, for every action, and the page says so.** A yes then means what `allow` means, for one call. It is the least to write. But it changes what a yes gives away in programs already written, and their authors never chose it. The page tells the person, not the author.

**The owner's answer,** given to the Desktop session on 2027-01-01 (UTC), when asked what the script should learn, with this way recommended: "go with your recommendation".

The first was recommended because of the rule against hidden defaults: the choice has a privacy consequence, so it is the author's, in source. What an action gets when it declares nothing is the narrower of the two, so no program already written gives away an answer. It also divides well: the route and the decision come first, and the line that adds the answer is grammar, with a proposal of its own.

**What it costs.** Until the author writes the line, a typed call cannot return the action's answer after a yes. The client must not hide that, or return an empty value in its place. It raises `CorvidAnswerNotShown`, which says: "The action ran. Its answer is not shown to the script that asked." The name is not `CorvidNotConfirmed`, so that no script takes it for a refusal and asks again.

**The page says what the asker will hear,** beside the two buttons: "It will hear whether this ran, not the answer.", or, for an action that declares it, "It will see the answer."

## One implementation

The route's answer, and who may read it, go beside `hold` and `decide` in `corvid-runtime/src/assistant_confirmations.rs`. `corvid serve` and a built server both call it, as they do for deciding.
**The answer is the one an action at `allow` gives.** `corvid serve` records a call's answer with the encoder that writes its reply (`execution_of` in `serve_cmd/activity_log.rs`), and a built server records the reply itself (`ffi_bridge/action_endpoint_exports.rs`); both end it through `Execution::answered`. The route reads that record, so what the reply withholds is withheld here. A test holds the two to the same JSON, with a field the reply withholds.

**What is kept, where, and for how long.** `end_confirmation` deletes the `waiting_confirmation` row when the person decides. The call's entry in `action_activity` stays, and already names the grant that asked (`requested_by`). It gains one column, the held call's ID. So nothing is kept that is not kept today but that ID, and it lives as long as the person's history entry. The grant's own end is what stops it from being read.

**Calls held before the upgrade** have no ID on their entry, and answer `404` for good: one already decided, and one still waiting, since the person may have its old page open, which does not say what the asker will hear.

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

None starts before the launch. The first two ship in one release.

1. The runtime's reading of an outcome, as the status alone, the kept ID, and both servers' route, with one test that runs the same calls on both. (pc for the runtime and `corvid serve`, read by Desktop; the built server's half as agreed with Mac.)
2. The sentence on the page that asks. (pc.)
3. The Python client's `wait_for_person`, tested against both servers. (pc.)
4. The line in source that lets the asker see the answer, on the interpreter and in native code. It is grammar both sides parse, so it has its own proposal first. That proposal also says what happens to a call that waits while the line is added or removed.

## Limits

- A script stopped while it waits loses its place: the person can still say yes, and the action runs. Asking again makes a second request. Keeping the place needs the held call to take a retry key, and is a later slice.
- The TypeScript client has no grants yet, so it has nothing to ask with.

## Stability

A new route and a new field, and no route that exists answers differently. As decided, no program already written gives away an answer, but the asker newly hears whether its call ran, which the release notes say. The third way would have changed what a yes gives away, a change of meaning under [the stability page](../stability.md).
