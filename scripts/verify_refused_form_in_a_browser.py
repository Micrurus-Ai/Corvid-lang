"""A refused form, in a real browser: what a person sees, reaches and hears.

A form is posted with values only the server refuses (text longer than the
rule allows, which a browser does not count), so the post is sent. The
server answers with the form again. In the browser this checks:

- the page's heading counts what to fix, and the list at the top links to
  each refused field;
- each field holds what was typed;
- focus starts on the first refused field, so a keyboard is already there;
- each refused field is marked invalid in the accessibility tree, and its
  accessible description is the sentence under it, so a screen reader says
  why when the person arrives;
- Tab moves from the first refused field to the next one;
- the form, corrected, is sent and accepted.

Readiness item 151 (the browser check of a refused form). It serves with
`corvid serve`; a built server draws the same page through the same
function (`corvid_runtime::refused_form`), held by `native_routes`.
"""
import argparse
import os
from pathlib import Path
from tempfile import TemporaryDirectory

from playwright.sync_api import expect, sync_playwright
from verify_reading_list import serve


PROGRAM = """import "std:ui" as ui
import "std:ui" use View

type Book:
    title: String where len_between(1, 80)
    author: String where len_between(1, 80)

traces: none

server library:
    route GET "/" -> html:
        adding = View(form_for("POST /books", "Add book"))
        return ui.page("Library", [adding])

    route POST "/books" form Book -> html:
        return ui.page("Added", [ui.text(body.title + " by " + body.author)])
"""


def check(browser, url):
    page = browser.new_page()
    page.goto(url + "/")
    title = page.get_by_label("Title")
    author = page.get_by_label("Author")
    too_long_title = "A" * 81
    too_long_author = "B" * 90
    title.fill(too_long_title)
    author.fill(too_long_author)
    # The browser's own check holds a text's longest length too. It is set
    # aside here, as for a browser that does not make it, so that the
    # server refuses and draws the form again.
    page.locator("form").evaluate("form => { form.noValidate = true; }")
    with page.expect_navigation() as sent:
        page.get_by_role("button", name="Add book").click()
    assert sent.value.status == 400, f"a refused form answers 400, got {sent.value.status}"

    # The heading counts what to fix; the list at the top links to each field.
    expect(page.get_by_role("heading", level=1)).to_contain_text("two things to fix")
    expect(page.locator('a[href="#corvid-field-title"]')).to_be_visible()
    expect(page.locator('a[href="#corvid-field-author"]')).to_be_visible()

    # The form again, holding what was typed.
    title = page.get_by_label("Title")
    author = page.get_by_label("Author")
    expect(title).to_have_value(too_long_title)
    expect(author).to_have_value(too_long_author)

    # Focus starts on the first refused field.
    expect(title).to_be_focused()

    # Each refused field is invalid in the accessibility tree, and is
    # described by the sentence under it.
    for field, name in ((title, "title"), (author, "author")):
        expect(field).to_have_attribute("aria-invalid", "true")
        sentence = page.locator(f"#corvid-refused-{name}").inner_text().strip()
        assert sentence, f"the {name} field has a sentence under it"
        assert "80" in sentence, f"the sentence says the limit: {sentence!r}"
        expect(field).to_have_accessible_description(sentence)

    # A keyboard moves on from the first refused field to the next.
    page.keyboard.press("Tab")
    expect(author).to_be_focused()

    # Corrected and sent again, the form is accepted.
    title.fill("Dune")
    author.fill("Frank Herbert")
    with page.expect_navigation() as sent:
        page.get_by_role("button", name="Add book").click()
    assert sent.value.status == 200, f"the corrected form is accepted, got {sent.value.status}"
    expect(page.get_by_text("Dune by Frank Herbert")).to_be_visible()
    page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", type=Path, required=True, help="the corvid binary to serve with")
    parser.add_argument("--channel", default="chromium", help="the browser channel to drive")
    args = parser.parse_args()
    cli = str(args.cli.resolve())
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "src").mkdir()
        (root / "src/main.cor").write_text(PROGRAM)
        with serve(cli, root, dict(os.environ)) as url, sync_playwright() as playwright:
            browser = playwright.chromium.launch(channel=args.channel)
            try:
                check(browser, url)
            finally:
                browser.close()
    print("a refused form: heading, values, focus, descriptions and keyboard order hold in a browser")


if __name__ == "__main__":
    main()
