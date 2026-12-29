# A generated form carries its rules to the browser

This page is the record the next release's notes copy under "what changed meaning" and "what was fixed". It is not a release's notes by itself.

## What changed meaning

- **A generated form holds a text's longest length before it is sent.** A field written `name: String where len_between(2, 20)` let the browser send any length, and the person learned of the limit from the server's answer. Its control now carries a `pattern` that holds both lengths, so text of 21 characters is not sent and the field says "Write text of 2 to 20 characters.", the sentence the server says. This is a change a person sees: a form that used to be sent and come back refused now stays where it is. The server checks every value as before, so nothing that was accepted is refused and nothing that was refused is accepted.

  Nothing typed or pasted is cut short. The control does not carry HTML's `maxlength`: it counts an emoji as two characters, so it would refuse text the server accepts, and it shortens a paste without saying so. Characters are counted as the server counts them, one for an emoji.

  A text that allows more than 100 characters is a box of several lines, which HTML gives no `pattern`. The page's forms script checks its length; without the script the server does, as before.

## What was fixed

- **The amount a refusal shows is one the field accepts.** A `Decimal` field held to `at_most_places(1)` was told "Write an amount such as 12.50.", an amount it refuses. It is now told "such as 12.5"; `at_most_places(0)` is shown `12`, and `between(100, 200)` is shown `100`. A field with no rule is still shown `12.50`. A field held to a `calc` of your own, which has to be run to know what it accepts, is told "Write an amount in digits, with a point before any decimals." The sentence is the same in a form before it is sent, in the server's refusal of a form or a JSON body, and on an action's own parameter, on `corvid serve` and on a built server.
- **A refused field is marked when the page shows the refusal without loading again.** A form on a page with a live connection, and a form in a region that shows its own result, said the refusal in a status line and left the field as it was. Each refused field now has `aria-invalid="true"` and the sentence under it, which the field is described by (`aria-describedby`), as on the refused form the server draws again; focus moves to the first refused field. The marks go when the field is changed, and when the form is sent again and the field is accepted.
- **A form in a region says why its input was refused.** It said "Request failed. Try again." for a refused input. It now says each refused field's label and sentence.

## If your code read the page

[What may change](../stability.md) says output meant for people may be reworded at any time. The words of a refusal's `message` are for a person, and one of them changed (the amount shown, on a field with a rule); no key, `error` code or status changed. A test that compares a generated form's HTML byte for byte will see a `pattern` on a text field held to a length, `data-corvid-pattern` on a box of several lines, `data-corvid-refused` on a text field whose rule allows empty text, and another amount in `data-corvid-unreadable` on a `Decimal` field with a rule.

## What is not covered

- An argument given on the command line to `corvid run`, or to a built program, is read without its parameter's rule in hand, and is still shown `12.50`.
- A browser other than Chromium was not driven. A browser too old to read a `pattern` with the `u` or `v` flag checks no length, and the server refuses as before.
- In a box of several lines the browser's own `minlength` counts a line end as one character where the server counts the two a form sends, so a text one short of its least length that holds a line end is stopped by the browser though the server would take it.
