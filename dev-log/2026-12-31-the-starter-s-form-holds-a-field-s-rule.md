# The starter's form holds a field's rule

## What was wrong

Four faults in what `corvid generate frontend` writes:

- `between(1, 9)` was in the contract, and the form sent 10.
- An empty `Decimal`, date or currency was sent as `""`.
- `Number(...)` changed a whole number past 2^53 without a word.
- The development server passed on every path that began with a route's first part, so `/stockroom` went to the app that answers `/stock`, and `/authors` to `/auth`.

## Decisions

- **One source for the rule.** `ContractBounds::rule` gives back the rule the bounds were written from. The pattern then comes from `text_pattern`, which moved to `corvid-public-json`, and the sentence from `why_a_rule_refuses`, as in the forms Corvid draws. Writing patterns for the starter by themselves would be a second copy.
- **The browser checks, and the form gives it the words.** The box has `min`, `max` and `pattern`, so the form still refuses with no sentence given. A copy of the rules in the React package was the other way, and would be a second check to keep right.
- **A whole number past 2^53 is refused.** Sending it as it was written would need the generated client to take an `Int` as something other than `number`, which would break every caller of it. A rule whose range goes past what a page holds is held to what it does hold, and the sentence is then the range's, not the author's.
- **An amount's range stays with the server,** as on Corvid's own forms: a browser compares no text with a number.
- **Only a `String` or a `Bytes` may be left empty,** when no rule refuses empty text.
- **A path is passed on with what lies under it.** A page of the developer's own at `/stock/new` still goes to the app when it answers `/stock`. Matching each route's whole shape was considered: the list would no longer be one a developer can add to by hand.

## The three tiers

The program declares a rule once. The server, Corvid's own forms, an assistant's tool and now the starter hold it and say it in the same words.

## Tested

On Windows, in Chrome: `scripts/verify_the_starter_in_a_browser.py`, with two new checks, at a phone's width and a desk's. A box refuses a number out of its range, a fraction, a short text, an amount that is none or is left empty, and a whole number past what the page holds; it says the server's sentence, and nothing is sent. `/stock` reaches the app, and `/stockroom` and `/authors` stay the developer's. Both checks fail on a starter written by an earlier build. `scripts/verify_react_package.py`, the form's own tests, the tests of `corvid-abi`, `corvid-public-json` and the pages' forms, `verify --corpus` and the launch check pass.

## Not tested

Firefox and Safari, a real screen reader, and Linux before the pull request's own run.
