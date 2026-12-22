# A form's own check says the rule's words before it is sent

Readiness item 245 (#1158).

**What was weak.** A form drawn by `form_for` puts a field's rule into the browser's checks (`min`, `max`, `minlength`, `required`, `pattern`), so a value the rule refuses is stopped before it is sent. The browser then said its own words ("Value must be less than or equal to 99"), and a person saw the rule's sentence, or the author's words from `else`, only for values the browser let through and the server refused.

**Design.** The server's sentence depends on why the text is refused, so one sentence per control would not always be the server's. A blank number is "Write a whole number." on the server, not the range. Each control carries the sentences that can apply, from the one writer of words (`refusal_words::Why::message`):

- `data-corvid-refused`: the rule's sentence (`why_a_rule_refuses`), on a control whose browser check comes from the rule. A rule the browser does not check is never said before sending.
- `data-corvid-unreadable`: the sentence for text that is no value of the field's kind (`Why::NotA(Kind::of(ty))`), on a number, an amount, and a choice, truth or time that must be filled. Text has none.
- `data-corvid-readable`: on an amount held to `at_most_places`, the pattern any amount matches. Its `pattern` holds both shape and places, and the page script needs it to tell too many places (the rule) from text that is no amount (the kind).

A new module, `page_forms/form-checks.js`, imported by the forms script and sent by both servers through `FORMS_SCRIPT_IMPORTS`, maps the browser's validity state to one of these and calls `setCustomValidity`: on load, on `input` and `change`, and on `invalid`. Bad input, a step mismatch and a blank non-text control get the kind's sentence. A blank text control, a range, a least length or a pattern gets the rule's. The browser's checks stay, so with no script the form refuses the same text in the browser's words. The message reaches a screen reader as the control's `validationMessage`, which the browser shows and exposes. Nothing the server checks changed.

The forms script now loads on a page whose `GET` form carries these marks (`needs_forms_script`). It only words the checks there; its submit handlers do nothing for a `GET` form.

**Alternatives.** One sentence per control (the rule's) was simpler, but a blank or unreadable value would then be told something the server does not say. An inline script was ruled out: pages load scripts only by `src` with an integrity hash. Adding the checks to `action-forms.js` itself would have mixed sending forms with wording their checks in one file.

**Found and fixed on the way.**

- *A refused form drawn again loaded no script*, on either server. Its `corvid_csrf` field therefore stayed empty, so a signed-in person could not send the corrected form, and its checks would have said the browser's words. Both servers now attach the forms script to it by the same rule: `corvid serve` through `PageScripts::attach_forms_script`, and a built server by passing the script's tag to the browser-answer run and attaching it in `browser_answer_exports`. Held by the new test.
- *A live page's field held to a rule of the program's own* (#1150's `described_field`) said "This value is not accepted." even when the rule had `else "..."`, because `Why::rule` has no words for a calc rule. The decoder gave the author's words. Both now ask one function, `corvid_public_json::why_a_rule_refuses`. Held by `browser_forms::tests::a_live_fields_own_rule_is_described_in_its_authors_words`.

**Tested.**

- `crates/corvid-cli/tests/a_forms_own_check_says_the_rules_words.rs` runs on `corvid serve` and a built server. It reads each control's sentences and posts 17 texts to a route's form and 2 to an action's form. Each post is refused with exactly the sentence the control carries for that case. The fields cover:
  - a ranged `Int`, blank, `7.5` and out of range;
  - text held to `len_between`, with and without `else`;
  - a calc rule with `else`;
  - an optional text and an optional `Int` with `else`;
  - a `Decimal` held to `at_most_places`, with too many places, no amount, and blank;
  - a blank `Bool` and a blank choice.

  It also checks that a refused form drawn again carries the same sentences and loads the script, and that both servers draw the same page. It failed before the change, with the reverse patch applied ("left: None, right: Some(\"Write a number between 1 and 99.\")"), and passes after.
- Unit tests in `browser_forms` (the controls' marks, and the live field's own-rule words) and `page_forms` (the script reads the marks the forms draw, and a `GET` form with marks gets the script).
- `scripts/verify_form_check_says_the_rules_words.py` drives Chromium on both servers. For each case it types a value, tries to submit, and checks that the form was not sent and that `validationMessage` equals the server's refusal of the same text. It then corrects the value and checks that the form is sent. It also checks the same on a refused form drawn again. It was added to CI beside the refused-form browser check.

**Not tested.** Browsers other than Chromium. A screen reader was not run: the check reads `validationMessage`, which is what the browser exposes. A form a page inserts after it loads gets its sentence when the browser checks it, through the `invalid` handler; no test inserts one.
