# Typed components

**Status:** proposed 2026-12-17, not built. Market readiness item 46. It adds grammar both tiers parse, so it waits one working day for an objection before anything is built.

It extends the direction already chosen in [writing a component in Corvid](../frontend-component-design.md): indented components, named state and inline click handlers.

## The problem

The board's card is drawn by a function that builds a list and appends to it (`examples/project_board/src/main.cor`, shortened):

```corvid-fragment
calc card_panel(card: Card, can_edit: Bool) -> View:
    controls = [ui.row([ui.tag(label_name(card.label), label_tone(card.label)), ui.avatar(card.owner)])]
    if can_edit:
        if card.owner == "":
            controls.append(View(button_for(take_card, card.id, "Take")))
        for destination in [Planned, InProgress, Done]:
            if destination != card.column:
                controls.append(move_button(card, destination, card.position, "Move to " + column_label(destination)))
    return ui.section(card.id.to_string(), card.title, controls)
```

Four things are weak:

1. **The shape of the page is hidden in list code.** A reader has to run the function in their head to see what it draws.
2. **A view is a string anyone can make.** `View` is a public record with one `html` field, and every form is wrapped as `View(button_for(...))`. So `View("<b>" + card.title + "</b>")` compiles, and a title holding a script runs in every reader's browser.
3. **Browser state has three spellings with different limits.** `component` holds one `Int`. `browser state` holds records, inside a function. `ui.derived_value("reading_minutes", ...)` names its function in a string.
4. **An assistant's access to browser state is set on the control.** `ui.assistant_action(label, "read_page", "record_page_read", ...)` names its handler in a string, apart from the function it runs.

## The design

```corvid-fragment
import "std:ui" use section, row, tag, avatar

component CardPanel(card: Card, can_edit: Bool):
    state moving = false

    section(card.id.to_string(), card.title):
        row:
            tag(label_name(card.label), label_tone(card.label))
            avatar(card.owner)
        if can_edit:
            if card.owner == "":
                button("Take") on click:
                    take_card(card.id)
            button("Move") on click:
                moving = not moving
            if moving:
                for destination in [Planned, InProgress, Done]:
                    if destination != card.column:
                        button("Move to " + column_label(destination)) on click:
                            move_card(MoveCard(card.id, destination, card.position, card.revision))
```

A page uses it as any view: `CardPanel(card, can_edit)` is a call that returns a `View`.

### Props

Props are ordinary typed parameters. A component only computes, as a `calc` does: it cannot read a table, call a model or use a tool. The page's agent reads the data and passes it in. A renamed column is then an error at the component that shows it.

### Children

A component's body, after its `state` and `change` lines, is the child list Corvid already has (`ui.grid:` and the lines under it), with two widenings that apply to every child list:

- **A call may take other arguments before its children.** `section(id, title):` passes the block as the last argument. Today only a bare name can take a block.
- **`if`, `else` and `for` take ordinary values.** Today a child `if` reads browser state only, and a child `for` is either keyed browser rows (`by`) or a live list (`ui.live`). Both keep their meaning.

`text` and `button` are the component's own two words, as in the prototype. Everything else is an ordinary function that returns a `View`, from `std:ui` or the program.

### Events

A click does one of two things, and the compiler knows which:

- **It changes this component's state.** `moving = not moving` runs in the browser, written there or as a named `change`.
- **It calls one declared `action`.** `take_card(card.id)` runs on the server.

A call to an action is checked as `button_for` checks it. A `Caller` is left out, because the server fills it from the session. It also draws what `button_for` draws: a form with the action's input and the CSRF field. So the button works before any script loads, and the server applies the same `requires`, rules and approval. The component adds no second path to an action.

A click that does both, or calls an agent or a tool, is refused, and the message says to declare an `action`.

### State

`state name = value` is made once for each copy of the component on the page. Its type comes from the value or is written: `state draft: String = card.title`.

**Where an `if` is decided depends on what it reads, and the difference matters for privacy:**

| The condition reads | Decided | When false |
| --- | --- | --- |
| props only (`if can_edit:`) | on the server | the children are never sent |
| state only (`if moving:`) | in the browser | the children are in the page, hidden |
| both (`if can_edit and moving:`) | refused | |

The third is refused because it would send controls the author meant to withhold. The message gives the fix, one `if` inside the other, with the prop outside. Hiding is never the protection: the action's `requires` is.

### Changes: naming what a component does to its own state

Most clicks write their change inline, under `on click:`. A change gets a name when two controls share it, or when an assistant may make it too:

```corvid-fragment
component ReadingCounter(goal: Int):
    state pages_read = 0

    change read_pages(count: Int where between(1, 20)):
        assistants: allow "Add pages to this session's count."
        pages_read += count

    text("Pages read: {pages_read} of {goal}")
    button("Read one page") on click:
        read_pages(1)
```

**A `change` is not an `action`.** An `action` is declared at the top of a file, runs on the server, and is checked against its `requires` for every caller. A `change` is declared inside a component, runs in the browser, and can only assign that component's state. It cannot call an action, an agent, a model or a tool, and it takes no `requires`, since nothing in a browser can enforce one. Writing `requires` on a change is an error that says to declare an `action`. Writing `action` inside a component is an error that says to use `change` for browser state, or to move the action to the top of the file.

**The source still decides what an assistant may do.** A change is offered to an assistant in the browser (through WebMCP) only when it has an `assistants:` line, the same line an action uses. With no line, no assistant is offered it, and an inline `on click:` can never be. `assistants: confirm` is refused by name until the page can ask the person. The tool is named after the change, so rewording or moving the button alters nothing for an assistant.

### Escaping

Text is escaped wherever it is shown, including inside `{...}`. `ui.trusted_markup(html)` stays the only way to insert markup, and it says so in its name.

To make that true, two things change:

- `form_for` and `button_for` can be written as a child directly, with no `View(...)` around them.
- `View(...)` around any other string gets a warning that names `ui.trusted_markup`. `corvid fmt` rewrites it. After the period in [the stability promise](../stability.md), it is an error.

## One thing to the compiler

The compiler already records each `button_for` and `form_for` as a use of its action. A component's controls join that record, so one declaration answers every question:

| Question | Answered by |
| --- | --- |
| What breaks if `MoveCard` gains a field? | an error at the component's `on click`, as at any caller |
| Which screens can call `move_card`? | `corvid callers` and `used_by` in `corvid graph`, naming `CardPanel` |
| What can an assistant do here? | the actions and changes that have an `assistants:` line |
| What can this click cost? | the action's worst case, which the graph already holds |
| What does the page send to the browser? | the props and state that browser code reads, listed in the application contract |

The contract gains a `components` list: props, state, changes, controls with the action each calls, and what is sent to the browser. A prop holding a `Secret` may not be read by browser code. Neither may a `Grounded` value yet, because its sources would be lost.

**The three tiers.** The backend checks the action once, for every caller. The interface gets its buttons, permissions and refusals from that action. An assistant gets an action or a change only where its own `assistants:` line offers it: showing one in a component exposes nothing.

## Permissions, streaming and screen state

- **Permissions.** `can_edit` is still passed by hand here. Item 50 can do better: a button's action is known, so a later proposal can decide whether to draw it from the action's own `requires`.
- **Streaming.** A component without state can be the row of `ui.stream` or `ui.live`, which take a function from an item to a `View`. One with state cannot yet, and is refused by name.
- **What an assistant may read.** A component shares none of its state. Item 53 decides how a screen declares what may be read.

## How it runs

**On the server,** a component lowers to a function that returns a `View`, as the prototype does. The interpreter and native code both run it with nothing new between them.

**Telling a prop from state** moves to the checker. Today the parser turns every child `if` into a browser condition before any type is known, so `if card.done:` on an ordinary record cannot be told apart from `if settings.enabled:` on browser state. The syntax tree keeps the `if`, and the checker decides from what it reads.

**In the browser,** the page's structure is already there. Only expressions that read state, and the handlers, are compiled, through the existing WebAssembly path. Today that path takes numbers, booleans and text, with no loops or records. A record in state is passed as its fields, as `ui.derived_value` does now.

The other way was to send the component as data and evaluate it in JavaScript, as `ui.stream` does for its rows. That is a second evaluator of Corvid in another language, and its whole numbers would be JavaScript's. It is not widened here.

**Scripts** are attached because the page holds a component with state. The author no longer chooses `ui.interactive_page`. A built server does not attach scripts yet; that is an open item on the [backend and AI roadmap](../backend-ai-roadmap.md), and slice 3 needs it.

**Identity.** A component with state inside a `for` needs `by card.id`, so its state follows the card. Leaving it out is an error. Today a page that refreshes after an action does a full reload, which would lose state. Slice 4 replaces the content in place and keeps the state of each component that is still there.

## Accessibility

Controls are native buttons with the author's words as their name. The compiler also knows that `moving` decides whether a region is shown and that the button changes it, so it writes `aria-expanded` and `aria-controls` itself. Text that shows state is announced when it changes. Focus stays on the button that was pressed, including after a refresh. Each is checked in a browser.

## What happens to the prototype

| Part | Decision |
| --- | --- |
| `component Name:` with `state`, `text` and `button ... on click:` | kept; the reading counter compiles unchanged |
| `state` as one whole number, not negative | widened to `Int`, `Bool`, `String`, plain choices and records of them; lists later |
| `text` ending in the state's name | widened: `{...}` holds a prop, a state or a field of one, anywhere in the text |
| a handler that only adds a fixed number | widened to any computation on state and props, or one action |
| no parameters | props |
| `canvas` and `panel` with `on drag` | kept as they are |
| `ui.assistant_action` and its handler string | replaced by a `change` with an `assistants:` line; the old form keeps working |
| `browser state` and `bind` in a function | kept; `bind` works on a component's state. Retired only once `corvid fmt` can rewrite it |

## Alternatives considered

- **A `view:` block inside the component.** One more word and one more level of indentation, to say what the lines already show.
- **Components as functions returning lists of views.** No new grammar, and it is what the board does today. State and events then go back to strings.
- **`button("Take", on_click = () => take_card(card.id))`.** Familiar from JavaScript. It brings a second lambda spelling, and hides that the call leaves the browser.
- **`button_for` as the only way to call an action.** It stays for use outside components. Inside one, local and server clicks would be written in two unrelated ways.
- **`action` for a browser change too,** which the first draft of this proposal used. It gives the word two meanings. An action is the operation that is checked on the server, and a reader would take one inside a component to be checked as well.
- **`event read_pages(...)`.** The event is the click. This is what the click does, and an assistant makes the same change with no event at all.
- **`local action`.** It keeps the confusion, with one more word to notice.
- **Only `on click:`, with an `assistants:` line inside it.** Shortest for one button. The tool would then have no name except the button's words, so rewording the button would break the assistant, and two buttons could not share a change.
- **Letting a component read tables.** Shorter at first. The screen's data would then come from many places, with one query for each card in a list.

## Slices

Each runs on `corvid serve` and in a built server, held by one test that compares the two, before the next begins.

1. **Props, children and server actions.** No browser code. Includes the contract, `corvid callers` and the graph. The board's card becomes `CardPanel` without its `moving` state. *Native half:* `button_for` in a built program, which [forms in a built program](forms-in-native-code.md) plans.
2. **Escaping.** Forms as children, and the warning on `View(...)`.
3. **State.** Conditions and text that read it, the accessibility marks, and the refusals above. *Native half:* page scripts in a built server.
4. **State that survives a refresh,** and keyed components.
5. **Named changes,** with the assistant's tool.
6. **Action results in the component:** waiting, refused and done, and state used in an action's input. Until then, an action's input that reads state is refused by name.
7. **Lists in state.** Then the rest of the board is rewritten and measured against today's: lines, bytes sent, and time to a working page.

Out of scope: styles that belong to a component, routing in the browser, and components written in JavaScript.

## Stability

Everything here is added, except the warning on `View(...)`, which follows the promise's period and has a rewrite. `component` and `state` keep their meaning only where they have it now, and `change` has one only inside a component, so a program that uses them as names still compiles.

## What is not known

- **No outside reader has tried this syntax.** The earlier design asked for developers to predict what each form does before it was adopted, and nobody has yet. The private testers could be asked.
- **Nothing here has been compiled.** The limits described are read from the code on `main` at `b43b4434`.
- **The cost of one WebAssembly call for each expression** on a page with many cards is not measured. Slice 3 measures it on a board of 200 cards before slice 4 starts.
