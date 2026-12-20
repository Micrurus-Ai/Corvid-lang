# A refused form is checked in a browser

The last open part of readiness item 151. The refused form has come back holding what was typed, with the sentence under each field and focus on the first, on both servers since 2026-12-17; its tests read the page's HTML. "Accessible by default" asks that a page Corvid writes be checked in a browser, and the accessibility walk does not post forms.

`scripts/verify_refused_form_in_a_browser.py` serves a small library app with `corvid serve` and drives Chromium. It posts titles longer than the rule's 80 characters, which a browser does not count (it counts UTF-16 units, so no `maxlength` is drawn), so the post reaches the server. On the page that comes back it holds:

- the status is 400 and the heading says "two things to fix", with a link to each field at the top;
- each field holds what was typed;
- focus is on the first refused field;
- each refused field is `aria-invalid` and its accessible description, as the browser computes it, is the sentence under it, which says the limit;
- Tab moves from the first refused field to the second;
- the corrected form is sent and accepted.

It runs in CI's job that already drives the board in Chromium. The accessibility walk's list of what it does not cover now points to it.

## Tested

- The script in WSL with Chromium (Playwright from the measure's environment), against a `corvid` binary: it passed. The binary was the one in the shared build directory, built from the branch of #1086 (a test calls an action as a person): rebuilding from this branch's sources stopped on a stale artifact of that branch. #1086 does not change the refused form or the page script, so the page is main's; CI builds this branch clean and runs the script.

## Not tested

- Not seen failing: this is a new check of behaviour already built, not a fix. What each line would catch is the property it names.
- A built server in a browser: it draws the page through the same function (`corvid_runtime::refused_form`), held on its HTML by `native_routes`.
- A screen reader itself: the accessibility tree is what one reads.
