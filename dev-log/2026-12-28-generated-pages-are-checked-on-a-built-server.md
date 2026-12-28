# Generated pages are checked on a phone and with a screen reader on a built server too

The browser check of the pages Corvid generates (no page scrolls sideways at 375 px, every page says its viewport, a row's button is named for its row, a sent form is announced, Approve and Deny look like buttons, a corrected field loses its mark) drove only `corvid serve`. A built server draws the same pages through the same code. Until now, though, nothing in a browser held that.

## What changed

`scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py` now runs every check twice:
- once on `corvid serve`;
- once on the server that `corvid build --target=server` makes, started with `--dev-sign-in` on a free port.

Each server gets its own data directory, migrated the same way. Each check's name starts with its server, so a failure says which one. Screenshots go to a `serve` and a `built` folder. The CI step is unchanged: it already runs the script, which now covers both.

## What it found

On macOS, both servers fail one check: "the development sign-in does not scroll sideways" at 375 px. The sign-in page names the file its users are kept in. A macOS temporary path (`/var/folders/...`) is one word too wide for the screen, so the page is 592 to 598 px wide. Linux CI paths are short, so CI never saw it.

The cause is in Corvid's built-in look: it does not wrap a word that does not fit. Fixing it there protects every generated page. But the look belongs to the interface session, and the fix changes what `corvid serve` sends, so it is filed as readiness 756 and handed to that session. It is not patched on this one page.

Readiness 779 was done by #1530 but never ticked; it is ticked here.

## Tested

- Locally, on macOS with Chromium, the script ran against `corvid` built from `main`: 96 of 98 checks passed. The two failures are the sign-in width above, one on each server. Every other check passes on both.

## Not tested

- The script on Linux in CI. That run happens on this pull request.
