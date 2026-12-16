# A refused form comes back, and says what to do

**Status:** proposed 2026-12-16, sent to the macOS session because both servers answer through `corvid_runtime::browser_answers`. Market readiness item 151, with 167.

## The problem

Five AI testers built applications of their own on 0.2.4. Four of them met this, and one called it "the point where someone decides the built-in forms cannot be shown to real users".

A person fills in a form made by `form_for` and one value is refused. The browser leaves the page and shows:

> **add_item did not run**
> [0..0] `NewItem.owner_email`: Write an email address, like ana@example.com (this value is "not-an-email", which `looks_like_email` refuses)
> Back

The form is gone, and so is what they typed. The heading is the action's name in the source. The message carries the type's name, the rule's name and a position that means nothing to them.

Three other pages have the same shape:

| The person | Sees today | Missing |
| --- | --- | --- |
| is not signed in and presses a button | "remove_item did not run", "authentication required", Back | A way to sign in. The authentication guide says one is shown. |
| is signed in without the permission | "Forbidden", "insufficient authority", Back (to the same refusal) | What is needed, and that signing in as someone else is the way |
| asked for something that needs approval | "write_off is waiting for approval", "Approval serve-17974…-0", Back | That it worked, and where to see how it ends |

## The design

Two slices. The first changes words and links only. The second brings the form back.

### Slice 1: every page says what happened and what to do

One rule for all four pages: **a heading a person reads, one sentence, and the next step as a link.**

The action's name is said the way a field's label already is: `add_item` is "Add item", by the function that turns `due_date` into "Due date". There is one implementation of that today, in the form's drawing; it is lifted so the page uses the same one.

| Case | Heading | Sentence | Next step |
| --- | --- | --- | --- |
| A value was refused | "Add item: one thing to fix" | The rule's own message: "Write an email address, like ana@example.com" | Back |
| Not signed in | "Sign in to continue" | "Add item needs you to be signed in." | A link for each way to sign in (the links `sign_in_ways` already makes), then Back |
| Signed in, not allowed | "You cannot do this" | "Add item needs the permission `shelf.remove`, which your account does not have." | "Sign in as someone else", then Back to the page they came from, not to the refusal |
| Waiting for approval | "Sent for approval" | "Write off is waiting for someone to approve it." | "See where it stands" to the address the reply already gives as `poll`; for someone who may decide, "Open approvals" |

What is taken out of a message a person reads: the position (`[0..0]`), the type's name (`NewItem.`), and the rule's name with the value echoed back in a parenthesis. The JSON a program gets keeps `field`, `rule` and `message` as they are; this slice does not change any JSON.

**Naming the permission.** A refusal says which permission is missing only to a signed-in person, and names only what the action itself declares in `requires`, which is in the published contract already. It does not say which roles grant it.

### Slice 2: the form comes back

A refused form post to an action is answered with a page that holds **the form again**: the same form `form_for(action, ...)` draws, with what the person typed in each field, and the message under the field it is about. Focus goes to the first refused field, and the message is tied to its field so a screen reader says it.

- The status stays `400`. A browser shows the page; a program that sends JSON is answered as today.
- The form is drawn by the code that draws `form_for`, given the values and the refusals. It is the action's form, not the page it came from: Corvid cannot re-run a person's page with their half-filled form in it, and does not pretend to.
- "Back" stays, to the page they came from.
- With the page's script on, nothing changes for now: the script already shows a refusal without leaving the page. This is what a person sees with no script, and what a tester sees with `curl`.

Every refused field is shown, not only the first. That depends on readiness item 168 (all refusals in one answer) and is built with it; until then the form comes back with the one message.

## What is not chosen, and why

- **Let the author write the page.** A customisable refusal page is the usual answer, and it moves the work to every developer. Corvid draws the form, so Corvid can bring it back. A page of one's own is a later widening, not the default.
- **Redirect back to the page with the error in the address.** The typed values would be lost or travel in the URL, where they are logged.
- **Keep the JSON's words on the page.** A program wants `NewItem.owner_email` and the rule's name. A person wants the sentence the author wrote after `else`.
- **Name the role to ask for.** It tells an outsider how the organisation is arranged. The permission is already public in the contract; roles are not.

## The three tiers

- **Backend.** One refusal, held once: the field, the rule's message, the rule's name. JSON carries all three; the page carries the message.
- **Interface.** A person gets their form back with their words in it and the message where the mistake is, from nothing the developer wrote.
- **AI.** An assistant calling the same action gets the same refusal as typed data, and can correct the one field. It never sees a page.

## Accessible by default

Each page has one `h1`, a focus that lands on the first thing to do, and links that say where they go. In slice 2 each message is tied to its field with `aria-describedby`, the refused field is marked `aria-invalid`, and a summary at the top links to each refused field. Checked in a browser with a keyboard and a screen reader's tree before it ships.

## Stability

No JSON changes, no status changes and no address changes. The words on four pages change; tests that hold the old words change with them. Nothing a program reads moves.

## Who builds what

- **Desktop:** both slices in `corvid_runtime::browser_answers` and the form's drawing in the interpreter, with the tests for `corvid serve`.
- **Mac:** nothing to build. The 21-request test that holds both servers to the same answers gets its expected words changed in the same pull request. Slice 2 gives `action_form` one more argument (the form to show, when there is one); a built server passes none until forms are built there, and gets slice 1's page.

## Slices

1. **Words and links** on the four pages, the action's name as a label, and nothing but the rule's message for a refused value. Tests: each page's heading, sentence and links, for both servers; no `[0..0]`, type name or rule name on any page.
2. **The form comes back**, with the typed values, the message under its field, and focus on it. Tests: a refused post answers `400` with a form whose fields hold what was sent; the message is tied to its field; a keyboard reaches the field first. In a browser.
