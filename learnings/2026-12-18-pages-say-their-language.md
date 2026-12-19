# The pages Corvid writes itself say their language

2026-12-18

The pages the runtime draws without a program writing them now start with `<html lang="en">`, so a screen reader reads them in English instead of guessing:

- the sign-in page and the pages that walk a person through steps;
- the page shown when a form is refused;
- the approver's pages;
- the evaluation report `corvid eval` writes.

A page a program draws with `ui.page` does not say its language yet. That language belongs to the program, and a proposal for how a program declares it will follow.

To check an app's pages yourself, `scripts/accessibility_walk.py` opens each page in Chromium in light and dark, checks it with axe-core, and walks it with Tab to find a control that takes focus without showing it:

```
python scripts/accessibility_walk.py --url http://127.0.0.1:8080
python scripts/accessibility_walk.py --every-example --cli target/debug/corvid
```

The script's opening comment lists what it does not reach: pages behind a route with a parameter that no page links to, pages reached only after a form is posted, whether a change made without a reload is announced, and built servers.
