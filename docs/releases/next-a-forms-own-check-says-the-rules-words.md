# A form's own check says the rule's words before it is sent

This page is the record the next release's notes copy under its own heading, because what a form drawn by `form_for` says, and which pages load the forms script, changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

- **The browser's message is the server's sentence.** A form drawn by `form_for` keeps the browser's own checks (`min`, `max`, `minlength`, `required`, `pattern`). When one of them refused a value, the browser said its own words, such as "Value must be less than or equal to 99". It now says the sentence the server answers for the same text: "Write a number between 1 and 99.", the words after a rule's `else`, or "Write a whole number." for a number field left blank. This is the message shown beside the field and read by a screen reader.
- **Each control carries its sentences.** A control the browser checks has a `data-corvid-refused` attribute holding its rule's sentence, and a number, amount, choice or time a `data-corvid-unreadable` attribute holding the sentence for text that is no value of its kind. An amount held to `at_most_places` also has `data-corvid-readable`. A program or test that compares a form's HTML whole sees the new attributes.
- **More pages load the forms script.** A page whose form only reads (`GET`) loads `/target/wasm/action-forms.js` when a control carries those sentences. A form sent back after a refusal now loads it too, on `corvid serve` and on a built server, so it fills the `corvid_csrf` field on submit as the form it replaces did. The script also loads `/target/wasm/form-checks.js`, which both servers send.
- **A live page's field held to a rule of your own says your words.** Its `refused` sentence was "This value is not accepted." even when the rule had `else "..."`; it is now those words, as the server's refusal says.

## Who is affected

A program, test or page script that reads the browser's own validation message of a generated form, compares a generated form's or a refused form's HTML whole, or reads the `refused` sentence of a live page's field held to a calc rule.

## What to do

Read the new message or attributes in place of the old. No answer of a server, and nothing it accepts or refuses, changed.
