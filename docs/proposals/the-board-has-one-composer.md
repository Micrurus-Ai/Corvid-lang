# The board has one composer

**Status:** decided by the owner 2026-12-14 and built in the same change.

## The problem

The board made by `corvid new board` had three boxes beside its columns: **Title** with *Add card*, **Goal** with *Plan into cards*, and **Request** with *Ask the assistant*. Each was a form for one action. The owner, looking at the page: this should be typed into one text composer, and the AI works out what is meant, so these do not need to be on the page.

Three boxes ask the person to sort their own sentence into the right box before writing it. That is the work a model is for, and the starter is the first thing a visitor sees of how Corvid joins a page, a server and a model.

## The design

One composer. The person writes, and presses **Send**.

```corvid-fragment
type CardMove:
    card: Int
    to: Column

choice Step:
    Plan(goal: String)
    Add(title: String)
    Move(moves: List<CardMove>)
    Say(text: String)

prompt next_step(message: String, board: BoardScreen) -> Step:
    """
    A person is using a task board. Its cards, and the one they have selected, if any: {board}
    They write: {message}
    Answer with one step. Plan when they give a goal to break into cards. Add when they name one new card.
    Move when the message means cards belong in another column: give each card's id and where it goes.
    Say a short reply only when there is nothing to change on the board.
    """
```

The model is given the message and the board as typed data, the same `BoardScreen` the page and an outside assistant read, and answers with one typed step. (Amended the same day, at the owner's suggestion: the model first saw only the selected card and could move only it. Shown the board, it names cards by id, so one sentence moves several cards to different columns.) The application carries the step out by calling the action a button or a program would call: `plan_goal`, `add_card`, `move_card`. The model never writes to the table; it names a step, and the same checked, permitted, recorded actions do the work.

The page shows the reply under the composer, and the activity list shows what was done, as before.

## Amendment, 2026-12-14: cards as a planning tool draws them

The owner, on the film: make the cards real, like the cards of a real planning tool. A card was a title. It is now a label for the kind of work (`Feature`, `Fix`, `Chore`, `Research`), its number, a title, an estimate in points and an owner.

- **The model fills them in.** `plan` returns `List<NewCard>`, each with a title, a label and an estimate, and `Add` carries a whole `NewCard`. A label is a choice and an estimate is `Int where between(1, 13)`, so an answer outside them is refused before it reaches the table.
- **A new card belongs to nobody.** A card with no owner has a **Take** button (`take_card`), which makes it the caller's. A first version gave a composer's card to whoever wrote the message; that put a person's name on the board the model is shown, and the recorded answers then matched for one name only.
- **Three small pieces in `std:ui`** draw them and are for any page: `ui.tag(label, tone)`, `ui.detail(text)` and `ui.avatar(name)`, which shows a name's initials.

Considered and not chosen: due dates and priorities (more fields than a starter should ask a reader to follow), and an `Option` owner (an empty name already draws no badge).

## What stays

- **The three actions stay declared and served.** A program, the generated client and an assistant the person allows call them directly. Only their forms left the page. An author who wants a form back writes `form_for(add_card, "Add card")`.
- **The cards' own buttons stay.** Selecting and moving a card by hand needs no sentence.

## With no key

A new project answers from recorded answers. The starter ships ten, written by `scripts/write_board_starter_answers.py` from real board states: "Launch the newsletter", "Add a card to book the venue" and "Move this one to Done" on a new board, and after the plan, one sentence that moves four cards. Because the model is shown the whole board, a recorded answer belongs to one exact board. Anything else says the assistant could not answer and how to set a key, and changes nothing.

This is a real cost of the design and it is stated here plainly: before, a person with no key could add a card with any title by typing it. Now, with no key, only the recorded sentences do anything. It is accepted because the starter exists to show a model working inside an application, the page says what to do, and the action is one `form_for` away.

## Alternatives considered

- **Keep the three boxes and add a composer.** Two ways to do each thing, and the page gets busier.
- **Let the model call the actions as tools, as an outside assistant does.** That path exists and needs the person to confirm each call. A composer inside the application is the application's own feature: it asks for a typed step and carries it out itself, with the person's own permission.
- **Guess without a model** (a message with no key becomes a card title). It would make the offline starter more useful and would be a behaviour the author did not write and the reader cannot see.

## Using all three tiers

This is the cross-tier design itself. One typed `Step` is the contract between the model and the application; one set of actions serves the page's buttons, the composer, a program and an outside assistant; and the compiler checks the composer's use of each action like any other call, so renaming `add_card`'s input points at the composer too.

## Non-scope

- A conversation. The composer takes one message and shows one reply.
- More than one kind of step from one message (a plan and a move together). One message can move several cards.
