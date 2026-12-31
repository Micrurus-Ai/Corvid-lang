# A corrected form keeps its place

Found in the reviews of #1484 and #1150.

## What was wrong

- The tab keeps which form was sent by its position among the page's forms for that action. A refused form is drawn again alone, so its position became the first.
- A browser gives an unfinished number (`40e`, `-`) the same empty value as an empty control. The live page read both as "nothing" and wrote it into the field.

## Decisions

- **A position is carried over only from a refusal.** The page a refused form is drawn on is told by its marked fields, and only a page with one form for that action takes the earlier position. When the page it returns to has no such form, focus goes to the notice, as before.
- **An unfinished number is a refused value,** told in the rule's words, and what was typed stays in the control.

## Left for later

The review of #1484 also found that nothing is said when the form was the last one on its page. Saying it needs the page script on a page with no form, and the server cannot tell which page that is. It is set aside until after the launch, on the branch `a-page-with-no-form-left-says-done`, with what was found.

## Tested

On Windows, in Chrome, on `corvid serve` and on a built server: `scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py`, whose new case refuses and corrects the second of two forms and finds the focus in it, and `scripts/verify_live_page_optional_fields.py`, whose new case types `40e` and finds it kept and refused. Both faults were seen with the old scripts first, in a trial on a page of their own. `verify --corpus` and the launch check pass. The three other fixes of the same day were in the tree with it.

## Not tested

Firefox and Safari, and a real screen reader.
