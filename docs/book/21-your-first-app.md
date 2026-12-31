# Your first application

This chapter builds one small application from an empty directory: a page with a list and a form, input that is checked, data that is kept, one step done by a model, sign-in, an action that waits for a second person, and a test. It is the shortest way from the [quickstart](02-quickstart.md) to something a person can use. Each part names the chapter that goes deeper.

The application is a lending shelf for an office: what can be borrowed, a form to add something, a model that sorts each thing into a kind, a "Remove" button for the shelf's keeper, and a write-off that a keeper must approve.

## Start the project

```sh
corvid new shelf --web
cd shelf
```

Replace `src/main.cor` with the program at the end of this chapter, or type it part by part as you read. Delete `answers/summarize.jsonl`, which belongs to the starter program.

## 1. What is kept: a database and a table

```corvid-fragment
database shelf:
    engine: sqlite
    location: "shelf.sqlite"

choice Kind:
    Book
    Tool
    Cable
    Other

table Item:
    key id: Int numbered
    name: String where len_between(2, 60) and not_blank
    owner_email: String
    value_eur: Int where between(1, 2000)
    kind: Option<Kind>
```

A `table` is a type whose rows are stored. `key id: Int numbered` lets the table number each new row. A `choice` is a value that is one of the names listed. `Option<Kind>` is a kind or nothing.

The words after `where` are rules. A value that breaks one is refused wherever it comes from. A form or a JSON request is answered with what to fix. A value your own code computes stops the request instead, because the line that built it is at fault; when the value is a person's that your code only tidied, ask the rule first, with `Item.name.check(value)`, and answer them: see [Types](05-types.md#ask-a-rule-before-storing).

Create the table with two commands. The first writes a file of SQL for you to read; the second applies it.

```sh
corvid migrate plan
corvid migrate up
```

Run both again whenever you change a table. More in [Tables](20-tables.md).

## 2. What a person sends: a type with rules

```corvid-fragment
calc looks_like_email(s: String) -> Bool:
    return s.contains_regex("^[^@ ]+@[^@ ]+[.][^@ ]+$")

type NewItem:
    name: String where len_between(2, 60) and not_blank
    owner_email: String where looks_like_email else "Write an email address, like ana@example.com"
    value_eur: Int shown as "Replacement value (EUR)" where between(1, 2000)
```

`NewItem` is what the form will send: the fields a person fills in, without the ones the program supplies. A `calc` is a function that only computes. Any `calc` that takes the value and returns a `Bool` can be a rule, and the text after `else` is what the person is told. A form labels each field with its name, so `owner_email` is "Owner email"; `shown as` gives a field a label of your own. The rules a field can carry are in [Types](05-types.md).

## 3. One step by a model

```corvid-fragment
prompt classify(name: String) -> Kind:
    "An office lends this item to colleagues. Is it a Book, a Tool, a Cable or Other: {name}"

agent kind_of(name: String) -> Option<Kind>:
    return try Some(classify(name)) else None
```

A `prompt` is a function a model answers. It returns a `Kind`, so the answer is one of the four names or the call fails; there is no text to parse.

**With no API key**, a new project answers prompts from recorded answers in `answers/`. Record one by adding a line to `answers/classify.jsonl`:

```json
{"asked":"An office lends this item to colleagues. Is it a Book, a Tool, a Cable or Other: \"Cordless drill\"","answer":"Tool"}
```

A question nobody recorded has no answer. `try ... else None` says what to do then: store the item with no kind. Without it the request fails, and the server's log shows the question and the line to add. `corvid serve` reads a recorded answer you add without a restart. A server you built with `corvid build --target server` reads the copy of `answers/` that the build placed in `target/bin/answers/`, so it uses a new answer after you build again; [recorded answers](../reference/recorded-answers.md#a-built-program-or-server) has the other ways.

**With a key**, a model answers anything a person types. Set `ANTHROPIC_API_KEY` (or another provider's) and `CORVID_MODEL`, and remove `answers = "recorded"` from `corvid.toml`. More in [recorded answers](../reference/recorded-answers.md) and [Prompts](11-prompts.md).

## 4. What can be done: actions

```corvid-fragment
action add_item(new: NewItem) -> Item requires anyone:
    return Item.add(new.name, new.owner_email, new.value_eur, kind_of(new.name))

action remove_item(id: Int) -> Result<Item, Conflict<Item>> requires permission("shelf.remove"):
    return match Item.get(id):
        Some(found) -> Item.delete(found)
        None -> Err(Deleted)
```

An `action` is something the application lets a caller do. It is defined once and used by the page's form, by a program that posts JSON to `/actions/add_item`, by `corvid act add_item` on the command line, and by an AI assistant you allow. Every action says who may call it, after its return type:

| Written | Who may call |
| --- | --- |
| `requires anyone` | Anyone, signed in or not |
| `requires authenticated` | Any signed-in person |
| `requires role("keeper")` | A signed-in person with that role |
| `requires permission("shelf.remove")` | A signed-in person whose role grants that permission |

Leaving it out is an error: there is no default.

What a program sends follows the action's parameters. An action that takes one record, as `add_item` does, is sent that record's fields themselves, not wrapped under the parameter's name: `{"name": "Stapler", "owner_email": "ana@example.com", "value_eur": 12}`, never `{"new": {...}}`. An action with any other parameters is sent one field for each: `remove_item` takes `{"id": 3}`.

## 5. Who people are: the identity block

An action that needs a signed-in person needs the program to say how people sign in and what they may do.

```corvid-fragment
identity office:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("office")
    roles:
        member: "shelf.view"
        keeper: "shelf.view, shelf.remove, approvals.decide"
```

| Line | What it decides |
| --- | --- |
| `provider google` | Who checks a person's password. Corvid never sees it. |
| `first_login: invited` | Who may sign in the first time: `invited` (only people you invited) or `open` (anyone with an account at the provider). There is no default, so an application is never open by accident. |
| `tenant: fixed("office")` | Which organisation's data a person belongs to. One fixed name for an application with one organisation. |
| `roles:` | Each role and the permissions it grants, as names of your own. `requires permission("shelf.remove")` asks for one of these names. `approvals.decide` is the one name Corvid knows: it lets a role approve what others ask for. |

**On your own computer you need no provider.** Start the server with `--dev-sign-in` and it adds a page where you sign in as any name with any of the declared roles. It works only on this computer.

Inside a route that `requires` a signed-in person, `actor` is that person: `actor.display_name`, `actor.permissions`. An action that wants to know who called it takes a parameter of type `Caller`, which Corvid fills in. A route with no `requires` has no `actor`. A route that says `requires anyone` lets everyone in, and its `actor` is `Some(person)` when someone is signed in and `None` when nobody is, so a public page can greet a signed-in person or offer a sign-in link. More in the [authentication guide](../guides/auth.md).

## 6. Something a second person must approve

```corvid-fragment
agent written_off(id: Int) -> String:
    if Item.get(id) == None:
        return "There is no such item"
    approve WriteOff(id)
    return match Item.get(id):
        None -> "There is no such item"
        Some(found) -> match Item.delete(found):
            Ok(gone) -> gone.name + " was written off"
            Err(_) -> "Someone changed the item first"

@approval(role: "keeper", risk: "write-off", data: "shelf item", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action write_off(id: Int) -> String requires permission("shelf.view"):
    return written_off(id)
```

`approve WriteOff(id)` marks the point that needs a person. The lines after it do not run until someone with the role named in `@approval` says yes, and nobody approves their own request. A member who asks is told the request is waiting; a keeper decides it on the page `/__approvals`. The role named must grant `approvals.decide`.

**Check the record before you ask.** Everything above `approve` runs when the request arrives, and `approve` asks whatever it is given. Written as the first line, it would ask a keeper to approve writing off item 999 when there is no item 999. So the agent looks first and answers at once when there is nothing to write off. It looks again after the approval, because the item may have been removed while the request waited.

A waiting request is kept in memory, so restarting the server loses it. To keep waiting requests, and who is signed in, across a restart, name a directory in `CORVID_SERVE_DATA_DIR` before you start the server. The server says which it is doing as it starts. More in [Approve](08-approve.md).

## 7. The page

```corvid-fragment
calc item_row(item: Item, can_remove: Bool) -> List<View>:
    cells = [ui.inline_text(item.name), ui.inline_text(kind_name(item.kind)), ui.inline_text(item.owner_email), ui.inline_text(item.value_eur.to_string() + " EUR")]
    if can_remove:
        cells.append(View(button_for(remove_item, item.id, "Remove")))
    else:
        cells.append(View(button_for(write_off, item.id, "Ask to write off")))
    return cells
```

`form_for(add_item, "Add to shelf")` draws the form for an action: one field for each field of `NewItem`, with the rules a browser can check itself. `button_for(remove_item, item.id, "Remove")` is one button that calls an action with a value. Neither needs HTML, and renaming a field of `NewItem` is a compile error at the form. When the action refuses what a person sent, the form comes back holding what they typed, with the reason under each refused field.

A page is a list of views: `ui.h1`, `ui.table`, `ui.section`, `ui.link`. A `route` serves it. The public page is at `/`; the keeper's page asks for a signed-in person and so can read `actor`.

The server says once what language its pages are written in: `page language: "en"`. Each page is then sent with `lang="en"`, so a screen reader reads it in the right voice. Leave the line out and `corvid check` warns that the pages do not say their language (`W0702`). More in [Browser views](19-browser-views.md#serving-a-form-and-its-result).

## 8. A test

```corvid-fragment
test a_recorded_item_is_sorted_and_an_unknown_one_is_left_unsorted:
    assert kind_name(kind_of("Cordless drill")) == "Tool"
    assert kind_name(kind_of("something nobody recorded")) == "Not sorted yet"
```

`corvid test` runs every `test`. A failed comparison prints both sides. A test has a database of its own, so a test that adds a row never touches the application's data. More in [Testing](15-testing.md).

## Run it

```sh
corvid check
corvid test src/main.cor
corvid migrate plan
corvid migrate up
corvid serve src/main.cor --listen 127.0.0.1:8080 --dev-sign-in
```

These are the next steps `corvid new` printed, with two additions the starter program did not need: the `migrate` commands, because this program has a table, and `--dev-sign-in`, because it has an `identity` block and you have no provider set up.

Open http://127.0.0.1:8080. Add something with the form. Then open `/keeper`: you are sent to sign in. Type a name, tick `keeper`, and the page has a "Remove" button. Sign in under another name as `member` in a second browser, ask to write something off, and approve it as the keeper at `/__approvals`.

## Call it from a program

Everything the page does, a program can do at the same addresses. Three things differ from a browser.

**A page that needs a signed-in person answers a program `401`.** A browser says it wants a page, and is sent to sign in. `curl` does not say so, and gets JSON:

```sh
curl -i http://127.0.0.1:8080/keeper
curl -i -H 'Accept: text/html' http://127.0.0.1:8080/keeper
```

The first is answered `401` with `{"error":"authentication required"}`. The second is answered as a browser is: `303`, to the sign-in page.

**A signed-in request that changes something carries two things.** Signing in sets two cookies, `corvid_session` and `corvid_csrf`. A `POST` sends both back, and repeats the value of `corvid_csrf` in an `X-CSRF-Token` header:

```sh
curl http://127.0.0.1:8080/actions/write_off -X POST \
  -H 'content-type: application/json' \
  -b 'corvid_session=<session>; corvid_csrf=<token>' -H 'X-CSRF-Token: <token>' \
  -d '{"id": 1}'
```

Without the header the answer is `403`, and says what to send. On a page you write nothing for this: a form made by `form_for` or `button_for` has a hidden `corvid_csrf` field, and the page's script fills it in from the cookie.

**A request that waits for approval is answered `202`**, with the address to ask at for the outcome. More in [Approve](08-approve.md) and the [authentication guide](../guides/auth.md).

## The whole program

```corvid interp
import "std:ui" as ui
import "std:ui" use View

identity office:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("office")
    roles:
        member: "shelf.view"
        keeper: "shelf.view, shelf.remove, approvals.decide"

database shelf:
    engine: sqlite
    location: "shelf.sqlite"

choice Kind:
    Book
    Tool
    Cable
    Other

table Item:
    key id: Int numbered
    name: String where len_between(2, 60) and not_blank
    owner_email: String
    value_eur: Int where between(1, 2000)
    kind: Option<Kind>

calc looks_like_email(s: String) -> Bool:
    return s.contains_regex("^[^@ ]+@[^@ ]+[.][^@ ]+$")

type NewItem:
    name: String where len_between(2, 60) and not_blank
    owner_email: String where looks_like_email else "Write an email address, like ana@example.com"
    value_eur: Int shown as "Replacement value (EUR)" where between(1, 2000)

prompt classify(name: String) -> Kind:
    "An office lends this item to colleagues. Is it a Book, a Tool, a Cable or Other: {name}"

agent kind_of(name: String) -> Option<Kind>:
    return try Some(classify(name)) else None

action add_item(new: NewItem) -> Item requires anyone:
    return Item.add(new.name, new.owner_email, new.value_eur, kind_of(new.name))

action remove_item(id: Int) -> Result<Item, Conflict<Item>> requires permission("shelf.remove"):
    return match Item.get(id):
        Some(found) -> Item.delete(found)
        None -> Err(Deleted)

agent written_off(id: Int) -> String:
    if Item.get(id) == None:
        return "There is no such item"
    approve WriteOff(id)
    return match Item.get(id):
        None -> "There is no such item"
        Some(found) -> match Item.delete(found):
            Ok(gone) -> gone.name + " was written off"
            Err(_) -> "Someone changed the item first"

@approval(role: "keeper", risk: "write-off", data: "shelf item", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action write_off(id: Int) -> String requires permission("shelf.view"):
    return written_off(id)

calc kind_name(kind: Option<Kind>) -> String:
    return match kind:
        Some(Book) -> "Book"
        Some(Tool) -> "Tool"
        Some(Cable) -> "Cable"
        Some(Other) -> "Other"
        None -> "Not sorted yet"

calc item_row(item: Item, can_remove: Bool) -> List<View>:
    cells = [ui.inline_text(item.name), ui.inline_text(kind_name(item.kind)), ui.inline_text(item.owner_email), ui.inline_text(item.value_eur.to_string() + " EUR")]
    if can_remove:
        cells.append(View(button_for(remove_item, item.id, "Remove")))
    else:
        cells.append(View(button_for(write_off, item.id, "Ask to write off")))
    return cells

agent shelf_page(can_remove: Bool) -> String:
    rows: List<List<View>> = []
    for item in Item.all().order_by(row -> row.name):
        rows.append(item_row(item, can_remove))
    columns = ["Item", "Kind", "Owner", "Replacement value", "On the shelf"]
    listing = ui.table("On the shelf", columns, rows)
    adding = ui.section("add", "Add something to the shelf", [View(form_for(add_item, "Add to shelf"))])
    links = ui.paragraph([ui.link("Keeper's view (sign in)", "/keeper")])
    return ui.page("Lending shelf", [ui.h1("Lending shelf"), listing, adding, links])

traces: none

server lending_shelf:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return shelf_page(false)

    route GET "/keeper" -> html requires permission("shelf.view"):
        return shelf_page(actor.permissions.contains("shelf.remove"))

test an_address_without_a_domain_is_not_an_email:
    assert looks_like_email("ana@example.com")
    assert looks_like_email("ana@example") == false

test a_recorded_item_is_sorted_and_an_unknown_one_is_left_unsorted:
    assert kind_name(kind_of("Cordless drill")) == "Tool"
    assert kind_name(kind_of("something nobody recorded")) == "Not sorted yet"
```

`traces: none` is about the program once it is served: `corvid serve` and the server you build keep no record of what people sent. The commands you run on your own machine still save what they ran, values included, under `target/trace`: `corvid run`, `corvid test` and `corvid act`. `corvid new` keeps that folder out of git. Set `CORVID_TRACE_DISABLE=1` in the environment and they save nothing. [What is recorded, and how to turn it off](../guides/observability.md#what-is-recorded-and-how-to-turn-it-off) lists every command.

## Not yet

- A field cannot be a calendar date. A date is text with a rule of your own that checks it, as `looks_like_email` checks an address here, and the browser shows a plain text box for it.

It is on the list of what is being built. [What works today](../reference/what-works-today.md) lists the rest.
