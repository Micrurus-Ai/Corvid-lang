# A refused form comes back, and says what to do

**Status:** decided 2026-12-16 with the macOS session, which read it from a built server's side; its five points are settled in "What a page is made from". Both servers answer through `corvid_runtime::browser_answers`. Market readiness item 151, with 167.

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
| Waiting for approval | "Sent for approval" | "Write off is waiting for someone to approve it." | "See where it stands" to the address the reply already gives as `poll` |

What is taken out of a message a person reads: the position (`[0..0]`), the type's name (`NewItem.`), and the rule's name with the value echoed back in a parenthesis. The JSON a program gets keeps `field`, `rule` and `message` as they are; this slice does not change any JSON.

**Naming the permission.** A refusal says which permission is missing only to a signed-in person, and names only what the action itself declares in `requires`, which is in the published contract already. It does not say which roles grant it.

### What a page is made from

A built server makes its page in a step of its own, after the handler, from the request's method and headers, the first answer's status and JSON body, the action's name, and what the program declares. It has no interpreter and no error object. So **every word on these pages comes from the answer's JSON and the program's declarations**, on both servers, through one function. Nothing is read from an error that only `corvid serve` holds.

- **The sentence for a refused value.** From the JSON as it is today, in this order: the `message` field when the answer has one (a rule of the program's own: it holds the author's sentence alone, with `field` and `rule` beside it); otherwise `path`, `expected` and `found` (a built-in rule), said as "Value eur must be a number between 1 and 2000. This is 0."; otherwise the `detail`, with a leading position and "form param" taken off. The third case is a form's own shape, which readiness item 166 folds into the first two.
- **The permission that is missing.** The `403` body says only "insufficient authority". The page is given what the action declares in `requires`, as a new field beside the answer (`Answered` in the shared code). `corvid serve` fills it from the action's declaration and a built server from its route table, which is made from the same declaration.
- **The action's name as a label.** The function that says `add_item` as "Add item" lives in `corvid-runtime`, where both servers can call it. A built server does not link the interpreter, so nothing a page calls may live there. The form's drawing calls the same function for a field's label.
- **Who may decide an approval.** *Revised 2026-12-21.* This page first offered "Open approvals" to someone who may decide. It is shown only to the person who made the request, and nobody decides their own approval: the reviewer check refuses a requester (`approval_reviewer::reviewer_of`, separation of duties). The link could only lead to a list where this request cannot be decided, so the page does not offer it, and no server is asked who may decide. The page an approval's own address shows (`approval_page`) still offers it to a reviewer who reads it.

### Slice 2: the form comes back

A refused form post to an action is answered with a page that holds **the form again**: the same form `form_for(action, ...)` draws, with what the person typed in each field, and the message under the field it is about. Focus goes to the first refused field, and the message is tied to its field so a screen reader says it.

- The status stays `400`. A browser shows the page; a program that sends JSON is answered as today.
- The form is drawn by the code that draws `form_for`, given the values and the refusals. It is the action's form, not the page it came from: Corvid cannot re-run a person's page with their half-filled form in it, and does not pretend to.
- "Back" stays, to the page they came from.
- With the page's script on, nothing changes for now: the script already shows a refusal without leaving the page. This is what a person sees with no script, and what a tester sees with `curl`.

Every refused field is shown, not only the first. That depends on readiness item 168 (all refusals in one answer) and is built with it; until then the form comes back with the one message.

### What stayed narrow in slice 2

Widened 2026-12-17 (#878): a built server draws forms and brings a refused one back as `corvid serve` does. What follows is kept as it was decided.

A built server does not draw forms yet: `corvid build` refuses a program that uses `form_for`. So a form posted to a built server by hand gets slice 1's page, where `corvid serve` brings the form back. That is a narrowing, named here and in the reference, and held by name in the test that sends the same requests to both servers: the one request is expected to differ, and says why. The widening, drawing an action's form in a built server's runner, is on the backend list under the built server and is the macOS session's to build.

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
- **Mac:** the widening of slice 2 for a built server, later. For slice 1 nothing: the test that sends the same requests to both servers gets its expected words changed in the same pull request, and `Answered` gains the declared `requires`, filled by both servers. Slice 2 gives the page one more input, the form to show when there is one.

## Slices

1. **Words and links** on the four pages, the action's name as a label, and nothing but the rule's message for a refused value. Tests: each page's heading, sentence and links, for both servers; no `[0..0]`, type name or rule name on any page. **Built 2026-12-17 on both servers**, the built server's part (naming the permission from its route table) by the session that owns it. "Open approvals" on the page after sending is withdrawn, not open: see "Who may decide an approval". A refused form's answer also gained the `field`, `rule` and `message` a refused JSON input has, so the page can show the author's sentence alone; that is an addition to the JSON, and the one change to it.
2. **The form comes back**, with the typed values, the message under its field, and focus on it. Tests: a refused post answers `400` with a form whose fields hold what was sent; the message is tied to its field; a keyboard reaches the field first. In a browser. **Built 2026-12-17 on `corvid serve`**, with every refused field shown at once (item 168). The form is drawn by the one function that draws `form_for`'s controls, which now also holds text that was sent and marks a refused field (`aria-invalid`, `aria-describedby` to the sentence under it, `autofocus` on the first); the list at the top links to each field. Widened 2026-12-17 for a built server with forms in native code (#878): a built server draws the refused form again through the same `corvid_runtime::refused_form::refused_form_page`, so the narrowing in "What stays narrow in slice 2" no longer holds. Checked in a browser 2026-12-21: `scripts/verify_refused_form_in_a_browser.py`, run in CI in Chromium, holds the values, focus on the first refused field, each field's accessible description and the Tab order.
