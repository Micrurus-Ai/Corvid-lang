"""The accessibility walk's focus check, on a page with no server.

`scripts/accessibility_walk.py` tabs through a page and reports each
control that takes focus without showing it. A component that keeps its
controls in a shadow root is what `document.activeElement` names when a
control inside it has focus, so the check follows focus into the shadow
root and judges the control there. These tests hold that a component which
draws focus inside itself, or around itself, passes; and that a plain
control, or a component, drawing no focus is still reported.

Needs `pip install playwright` and `playwright install chromium`; skipped,
saying so, when either is missing.
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

try:
    from playwright.sync_api import sync_playwright

    import accessibility_walk
except ImportError as missing:
    sync_playwright = None
    WHY_SKIPPED = f"Playwright is not installed ({missing}); pip install playwright"
else:
    WHY_SKIPPED = ""

PAGE = """<!doctype html>
<html lang="en"><head><title>Focus</title>
<style>
  /* No control on this page gets the browser's own focus ring. */
  :focus, :focus-visible { outline: none; }
  .ring:focus-visible { outline: 3px solid #005fcc; }
  around-card:focus-within { box-shadow: 0 0 0 3px #005fcc; }
</style></head>
<body>
  <button class="ring">plain with a ring</button>
  <inner-card label="day inside with a ring" ring></inner-card>
  <around-card label="day inside the card's ring"></around-card>
  <inner-card label="day inside with nothing"></inner-card>
  <button>plain with nothing</button>
<script>
  class Card extends HTMLElement {
    connectedCallback() {
      const root = this.attachShadow({mode: 'open'});
      const ring = this.hasAttribute('ring')
        ? 'button:focus-visible { outline: 3px solid #005fcc; }' : '';
      root.innerHTML = `<style>button:focus, button:focus-visible { outline: none; } ${ring}</style>`
        + `<button>${this.getAttribute('label')}</button>`;
    }
  }
  customElements.define('inner-card', class extends Card {});
  customElements.define('around-card', class extends Card {});
</script>
</body></html>"""


@unittest.skipIf(sync_playwright is None, WHY_SKIPPED)
class FocusIsFollowedIntoAComponent(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.playwright = sync_playwright().start()
        try:
            cls.browser = cls.playwright.chromium.launch()
        except Exception as error:  # noqa: BLE001 - becomes a skip that says why
            cls.playwright.stop()
            raise unittest.SkipTest(f"Chromium for Playwright is not installed: {error}; playwright install chromium")

    @classmethod
    def tearDownClass(cls):
        cls.browser.close()
        cls.playwright.stop()

    def unseen(self):
        page = self.browser.new_page()
        page.set_content(PAGE)
        found = accessibility_walk.focus_not_drawn(page)
        page.close()
        return [(control["tag"], control["text"]) for control in found]

    def test_a_component_that_rings_the_control_inside_it_shows_focus(self):
        # Of the two `inner-card`s, only the one drawing nothing is reported.
        cards = [text for tag, text in self.unseen() if tag == "inner-card"]
        self.assertEqual(cards, ["day inside with nothing"])

    def test_a_component_that_rings_itself_while_focus_is_inside_shows_focus(self):
        self.assertNotIn("around-card", [tag for tag, _ in self.unseen()])

    def test_a_component_that_draws_no_focus_is_reported(self):
        self.assertIn(("inner-card", "day inside with nothing"), self.unseen())

    def test_a_plain_control_is_judged_as_before(self):
        buttons = [text for tag, text in self.unseen() if tag == "button"]
        self.assertEqual(buttons, ["plain with nothing"])

    def test_only_what_draws_no_focus_is_reported(self):
        self.assertEqual(
            self.unseen(),
            [("inner-card", "day inside with nothing"), ("button", "plain with nothing")],
        )

    def test_every_control_on_the_page_was_reached(self):
        page = self.browser.new_page()
        page.set_content(PAGE)
        reached = []
        for _ in range(10):
            page.keyboard.press("Tab")
            found = page.evaluate(accessibility_walk.FOCUSED_CONTROL)
            if found is None:
                break
            reached.append(found["text"])
        page.close()
        self.assertEqual(
            reached,
            ["plain with a ring", "day inside with a ring", "day inside the card's ring",
             "day inside with nothing", "plain with nothing"],
        )


if __name__ == "__main__":
    unittest.main()
