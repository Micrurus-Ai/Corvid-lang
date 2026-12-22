# The board's composer: Corvid and the usual way

**Headline.** The composer of the starter board, written the usual way in TypeScript, is 396 lines in seven files. The whole board in Corvid, which also signs people in, keeps a history with undo and updates every open page, is 251 lines in one file.

Measured 2026-12-14. The Corvid count is of `examples/project_board/src/main.cor` with one composer that can plan a goal, add a card and move several cards by name, and cards that carry a label, an estimate and an owner.

## Reproduce

```sh
python benches/comparisons/board_composer/count_lines.py

cd benches/comparisons/board_composer/typescript
npm install
npm run check   # the TypeScript type-checks
npm test        # it does what the Corvid composer does, with a stand-in model
```

A line counts when it is not blank and is not only a comment. The TypeScript's test and package files are not counted.

## What is compared

The feature is the one the demo film shows. A person writes in one box. A model is given the message and the selected card and answers one typed step: plan a goal into cards, add a card, move the selected card, or say something. The application carries the step out through its own actions, each checked for who may call it and for what arrived.

| | The usual way (TypeScript) | Corvid |
|---|---|---|
| The shapes (`Card`, `Column`, `Step`, the inputs) | `shared/types.ts`, 37 lines | declared once |
| The shapes again, as checks on what arrives | `server/schemas.ts`, 21 lines | the same declarations, with `where` |
| The shapes again, as the schema the model is held to, the call, and reading the reply | `server/model.ts`, 77 lines | `prompt next_step(...) -> Step` and its text |
| The shapes again, as tables, and the queries | `server/db.ts`, 64 lines | `table Card:` and its methods |
| A route for each action: who may call, the check, the work | `server/routes.ts`, 88 lines | `action ... requires permission(...)` |
| The actions again, for the page to call | `web/api.ts`, 23 lines | not written: the page's forms post to the actions |
| The page | `web/Board.tsx`, 86 lines | `board_page`, with `form_for` and `button_for` |
| **Total** | **396 lines, 7 files** | **251 lines, 1 file, for the whole board** |

## What the count leaves out, in the usual way's favour

The TypeScript is only the composer and the cards it acts on. It assumes sign-in already exists and puts the caller on the request. It has no history of what was done, no undo, no update of other people's open pages, no drag and drop, no confirmation step for an outside assistant, no generated contract. The Corvid file has all of these, and they are in its 251 lines. Since this was first measured the Corvid board has also gained moving several cards in one message, and labels, estimates and owners on its cards; the TypeScript has none of these and its count is unchanged.

## What the count does not show

The line count is the smaller point. In the usual way the shape of a card, of a step and of each input is written four times: as a type, as a check, as a schema for the model and as a table. Nothing holds the four to each other. Add a column to the board and the type, the check, the model's schema and the table's constraint each need the same edit, and a missed one is found when a request fails.

In Corvid each is written once. The compiler checks the page's forms, the actions, the prompt's answer and the table against that one declaration, and a renamed field is an error at every place that used it, before anything runs.

## How the usual way was written

As a developer who knows the stack would write it for a small application: Express for the routes, Zod for the checks, the OpenAI SDK with a strict JSON schema for the model, Node's built-in SQLite for the tables, React for the page. Nothing is padded and nothing is golfed. The step the model answers with is a tagged union with named fields, which is the natural shape in TypeScript and shorter than Corvid's own wire form.

It is real code: it type-checks under `strict`, and its test runs the routes with a stand-in model and holds eleven checks, among them a planned goal, an added card, a move, a move with nothing selected, an unanswered message, a refused input and a refused caller.
