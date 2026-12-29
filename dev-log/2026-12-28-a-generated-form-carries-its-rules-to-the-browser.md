# A generated form carries its rules to the browser

Three findings of the AI testers' round on the nightly, readiness items 867, 873 and 893, about what a form made by `form_for` tells the browser about a field's rule. One pull request, one commit for each.

## What was wrong

Served with a small program before the change (`tip: Decimal where at_most_places(1)`, `fee: Decimal where between(100, 200)`, `units: Decimal where at_most_places(0)`, `name: String where len_between(2, 20)`, `story: String where len_between(0, 200)`):

- **867.** `tip`, `fee` and `units` each carried `data-corvid-unreadable="Write an amount such as 12.50."`, and the server answered `tip=abc` with the same sentence: an amount every one of the three rules refuses.
- **873.** `name` was `<input required minlength="2" …>` with nothing for its longest length, and `story` was a `<textarea>` with no check at all, so 21 letters were sent and came back refused.
- **893.** The refused form the server draws again already had `aria-invalid="true"`, `aria-describedby` and the sentence under the field. What did not was a refusal shown without loading the page again: a form on a page with a live connection wrote "Fee: Write a number between 100 and 200." into its status line and left the field unmarked, and a form in a `data-corvid-form-region` said only "Request failed. Try again."

## What was decided

**The example comes from the rule's own check.** `corvid_public_json::refusal_words::amount_such_as(rule)` tries `12.50`, `1.50` and `0.50`, each cut to the places the rule allows, then the range's bounds as written and brought to the places allowed, and gives the first that `Refinement::admits_decimal` accepts. That is the function a sent value is held to, so the example cannot drift from the rule. It was put beside the one writer of a refusal's words and not in a second place that words amounts. The other choice was a table of examples for each rule form; it would have been a second copy of what each rule accepts.

When nothing can be shown the sentence shows nothing: "Write an amount in digits, with a point before any decimals." This is said for a range and places no amount meets, and for a `calc` of the program's own, which has to be run to know what it accepts, and nothing that words a refusal can run one. Keeping `12.50` there would be the fault this fixes.

The rule reaches the sentence through `Why::in_a_place_held_to(rule)`, called by whoever reads a value and holds its rule: the JSON decoder for a record's field, a variant's field and an action's parameter, each server's reader of a form, and the form's own check. `Kind::Amount` is kept for a place with no rule, and for a rule `12.50` passes, so most refusals are the value they were.

**A text's length is a `pattern`, not `maxlength`.** The rule counts characters (`Refinement::admits_text` counts `char`s). `maxlength` counts UTF-16 units, so `maxlength="20"` refuses eleven emoji that the server accepts; and it truncates a paste without saying anything, which hides the rule. Twice the longest length would never be stricter than the rule, and would stop nobody at the right place. A `pattern` is read with the `v` or `u` flag, under which `[\s\S]` is one code point, so `[\s\S]{2,20}` counts as the server does, refuses the whole text and lets the forms script say the rule's sentence. Joined to `not_blank` the length is a lookahead: `(?=[\s\S]{1,30}$)[\s\S]*\S[\s\S]*`. `minlength` and `required` stay, so the form reads as it did to a browser with no script.

A box of several lines has no `pattern` in HTML. It carries the same pattern in `data-corvid-pattern` and `form-checks.js` checks it. A probe of the server showed that it counts a line end as the two characters a form sends (`a%0D%0Ab` is four characters to `len_between(4, 4)` and `a%0Ab` is three), so the script measures the text with each line end as two.

**A refusal shown without a reload is marked as the server marks one.** A new module, `page_forms/refusals-shown.js`, marks each field the answer's `refused` list names: `aria-invalid`, a `<p class="corvid-refused">` under the label, tied by `aria-describedby`, and focus on the first, which is where the server's page starts it. The status line still says every sentence. The marks go when the field is changed (as `refusals-clear.js` does for the server's page) and when a later answer does not refuse the field. A form in a region reads the `refused` list of a `400` and says it, in place of "Request failed. Try again."

Both servers send these scripts from one list, `corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS`, and draw every control in `corvid_runtime::browser_forms::control`.

## Stability

`docs/stability.md`: output meant for people may be reworded at any time, and the keys of output meant for programs stay. One sentence changed (the amount shown, on a field with a rule); no key, `error` code or status did. A page's HTML gained attributes. The one change a person sees, a form that is no longer sent with text too long, has its own heading in `docs/releases/next-a-generated-form-carries-its-rules-to-the-browser.md`.

## Found on the way

- Fixed here: a form in a region said nothing of why its input was refused.
- Reported, not fixed: a line end in a box of several lines counts as two characters against `len_between` on the server, because a form sends `\r\n`, and the stored text holds both; the browser's own `minlength` counts one.
- Reported, not fixed: the schema an assistant reads describes a `Decimal` as "such as \"19.99\"" whatever its rule, the same fault as 867 in another tier. `amount_such_as` is public so that description can use it.
- Reported, not fixed: an argument of `corvid run` or of a built program is read without its parameter's rule, so it is still shown `12.50`.

## Proof

- `corvid-public-json`: `the_amount_a_sentence_shows_is_one_the_places_rule_accepts`, `an_amount_shown_is_always_admitted_by_its_rule`.
- `corvid-runtime`: `a_text_rules_length_reaches_the_control`, `a_control_carries_what_the_server_would_say_before_it_is_sent`.
- `corvid-cli`, on `corvid serve` and on a built server: `a_generated_form_carries_its_rules_to_the_browser` (three tests: the sentences in a form, a JSON body and an action's parameter; the lengths the control carries against what the server accepts, in letters and in emoji; a refused form's marks and the scripts both servers send).
- In Chromium, on both servers: `scripts/verify_a_generated_form_carries_its_rules.py`, run by the CI step "A generated form carries its rules to the browser". Run against a `corvid` built before the change, on `corvid serve`, four of its five checks failed: the amount ("the server says 'Write an amount such as 12.50.'"), the length ("name holding 21 of 'x': was sent"), the region (no "Fee: …" in its status line) and the refusal without a reload ("aria-invalid is None"). The fifth, the refused form the server draws again, passed before and passes now.

Two browser checks, `verify_refused_form_in_a_browser.py` and `verify_generated_pages_on_a_phone_and_with_a_screen_reader.py`, got their refused form by sending text too long, which the browser now stops; both timed out waiting for the page. They set the browser's own check aside (`form.noValidate`) before sending, as a browser that does not make the check would, and pass. `verify_form_check_says_the_rules_words.py` gets its refused form from a day the program's own rule refuses, and now also types a code and a note that are too long.

Run here, in WSL, on the last commit's tree: the two unit-test sets (`corvid-public-json --lib`, 113 passed; `corvid-runtime --lib browser_forms page_forms`, 10 passed); the new both-servers test (3 passed); nine other both-servers and form tests of `corvid-cli` (27 passed) and three of `corvid-driver` (21 passed); and in Chromium the new script and six others that drive forms (the form's own check, the refused form, generated pages, a live page's optional fields, the board, declared screen state), each to its last line.

Not tested: each of the three commits by itself (the checks ran on the last); a screen reader (the browser's accessibility tree stands in); any browser but Chromium; a real live connection (the check stands one in that posts the form to the server, so the answer is the server's and the socket is not exercised).
