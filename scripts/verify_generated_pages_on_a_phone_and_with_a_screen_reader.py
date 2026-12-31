"""The pages Corvid generates, at a phone's width and as a screen reader is given them.

A small application (a table with eight columns, a button in every row, a
form, and an action a second person approves) is served with
`corvid serve --dev-sign-in`, and then by the server `corvid build
--target=server` builds, started with `--dev-sign-in`, and each is driven
in a real browser at 375 px and at a desk's width. Both servers draw these
pages through the same code; this holds that what reaches a person is the
same on both. It holds what `AGENTS.md` asks of every generated page
("Accessible by default"), for the things a tester with a browser found
missing (readiness items 705 and 707):

- no page scrolls sideways: a wide table scrolls inside its own named,
  focusable region, and the keyboard scrolls it;
- a word longer than the window is wrapped where it is drawn and widens no
  page (readiness item 756): the path of the file the development sign-in
  names, kept here in a folder with a long name, and a token shown in a
  heading, a paragraph, `code`, a link, a card, a row and a refused form's
  sentence; in a table's cell the word stays whole and the table scrolls;
- every page Corvid writes says its viewport: the application's pages, the
  approvals pages, the development sign-in, a refused form, a failure, a
  page that says where a request stands;
- the button in each row of a table has a name of its own, from its row;
- a form that was sent and accepted says so in a live region that was on
  the page, empty, before the words arrived, and focus goes back to the
  control that sent it, also when it was refused first and was one of two;
- Approve and Deny look like buttons, are reached with Tab and work from
  the keyboard;
- on a refused form, a field that is edited loses its mark, its sentence
  and its line in the list, and the heading counts what is left; corrected
  and sent, the form goes back to the page it was first on;
- under a finger every button, field and choice is at least 44 px high
  and wide, and a mouse still gets the smaller ones (readiness item 891);
- the text of all of this reads at 4.5:1 or more, in light and in dark.

What a refused form already did well is held too: the heading counts what
to fix, focus starts on the first refused field, and each refused field is
invalid and described by its sentence.

Every check runs, and each one that fails is listed; the exit code is 1
when any did. No screen reader runs here: what stands in for one is the
browser's accessibility tree (names, descriptions, roles) and the order in
which a live region and its words reach the page.

    python scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py --cli target/debug/corvid
"""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright

PROGRAM = '''import "std:ui" as ui
import "std:ui" use View

identity household:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("home")
    roles:
        member: "inventory.view"
        parent: "inventory.view, approvals.decide"

database home:
    engine: sqlite
    location: "home.sqlite"

table Item:
    key id: Int numbered
    name: String where len_between(2, 60) and not_blank
    room: String where len_between(2, 30) and not_blank
    value: Int where between(1, 100000)
    bought_on: String
    condition: String
    checks: Int

calc looks_like_date(s: String) -> Bool:
    return s.contains_regex("^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$")

type NewItem:
    name: String where len_between(2, 60) and not_blank
    room: String where len_between(2, 30) and not_blank
    value: Int shown as "Value (EUR)" where between(1, 100000)
    bought_on: String shown as "Purchase date" where looks_like_date else "Write a date as year-month-day, like 2024-03-15"

action add_item(new: NewItem) -> Item requires anyone:
    return Item.add(new.name, new.room, new.value, new.bought_on, "Good, with a few marks", 0)

action count_item(id: Int) -> String requires anyone:
    return match Item.get(id):
        None -> "There is no such item"
        Some(found) -> match Item.save(Item { checks: found.checks + 1, ..found }):
            Ok(kept) -> kept.name + " was counted"
            Err(_) -> "Someone changed the item first"

agent given_away(id: Int) -> String:
    if Item.get(id) == None:
        return "There is no such item"
    approve GiveAway(id)
    return match Item.get(id):
        None -> "There is no such item"
        Some(found) -> match Item.delete(found):
            Ok(gone) -> gone.name + " was given away"
            Err(_) -> "Someone changed the item first"

@approval(role: "parent", risk: "give-away", data: "household item", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action give_away(id: Int) -> String requires permission("inventory.view"):
    return given_away(id)

calc item_row(item: Item, signed_in: Bool) -> List<View>:
    cells = [ui.inline_text(item.name), ui.inline_text(item.room), ui.inline_text(item.value.to_string() + " EUR"), ui.inline_text(item.bought_on), ui.inline_text(item.condition), ui.inline_text(item.checks.to_string()), View(button_for(count_item, item.id, "Count it"))]
    if signed_in:
        cells.append(View(button_for(give_away, item.id, "Ask to give away")))
    else:
        cells.append(ui.inline_text(""))
    return cells

calc looks_like_address(s: String) -> Bool:
    return s.starts_with("https://")

type NewLink:
    address: String shown as "Address" where looks_like_address else "Write an address that begins with https://, not LONG_WORD"

action add_link(new: NewLink) -> String requires anyone:
    return new.address

agent long_words_page() -> String:
    word = "LONG_WORD"
    rows: List<List<View>> = [[ui.inline_text("Session"), ui.inline_text(word)]]
    card = ui.section("cards", "Cards", [ui.section("card", word, [ui.text(word)])])
    beside = ui.row([ui.text(word), ui.detail(word), ui.badge(word)])
    in_code = ui.paragraph([ui.inline_text("Kept in "), ui.trusted_markup("<code>" + word + "</code>"), ui.inline_text(" until it is used.")])
    listed = ui.unordered_list([ui.list_item([ui.link(word, "/")])])
    adding = ui.section("add-link", "Add a link", [View(form_for(add_link, "Add link"))])
    return ui.page_in_language("en", "Long words", [ui.h1(word), ui.text(word), in_code, listed, ui.table("Tokens", ["Name", "Token"], rows), card, beside, adding])

agent inventory_page(signed_in: Bool) -> String:
    rows: List<List<View>> = []
    for item in Item.all().order_by(row -> row.name):
        rows.append(item_row(item, signed_in))
    columns = ["Thing", "Room", "Value", "Bought on", "Condition", "Times counted", "Count", "Give away"]
    listing = ui.table("What we own", columns, rows)
    adding = ui.section("add", "Add something", [View(form_for(add_item, "Add to inventory"))])
    links = ui.paragraph([ui.link("Family view (sign in)", "/family")])
    return ui.page_in_language("en", "Home inventory", [ui.h1("Home inventory"), listing, adding, links])

agent twice_page() -> String:
    again = ui.section("again", "Add another", [View(form_for(add_item, "Add to inventory"))])
    return ui.page_in_language("en", "Add two", [ui.h1("Add two"), ui.section("one", "Add one", [View(form_for(add_item, "Add to inventory"))]), again])

traces: none

server home_inventory:
    page language: "en"
    route GET "/" -> html:
        return inventory_page(false)

    route GET "/family" -> html requires permission("inventory.view"):
        return inventory_page(true)

    route GET "/twice" -> html:
        return twice_page()

    route GET "/long-words" -> html:
        return long_words_page()
'''

# A word no browser may break between two of its letters unless the look
# says so: 200 characters with no space, hyphen or slash, as a token, an
# address or a file's name is. A page shows it in a heading, a paragraph,
# `code`, a link, a table's cell, a card, a row and a refusal's sentence.
LONG_WORD = "0123456789abcdef" * 12 + "01234567"
PROGRAM = PROGRAM.replace("LONG_WORD", LONG_WORD)

# The folder the servers keep their state in. The development sign-in page
# names the file its users are kept in, which is in this folder, so the
# page shows a path that is one long word, as it does wherever a
# temporary folder's path is long (macOS: readiness item 756).
STATE = "state_" + "kept_where_a_path_is_one_long_word_" * 3 + "0123456789"

THINGS = [
    ("Lamp", "Hall", 20, "2023-02-28"),
    ("Oak Dining Table", "Dining room", 1200, "2021-06-12"),
    ("Stand Mixer", "Kitchen", 340, "2022-12-25"),
    ("Television", "Living room", 650, "2023-11-24"),
]

# The look changes a button's colours over 0.15 s; a colour is read after.
SETTLED_MS = 400

PHONE = {"width": 375, "height": 812}
DESK = {"width": 1280, "height": 900}

# WCAG's relative luminance and contrast ratio, read from the computed
# colours of an element and the first opaque background behind it.
CONTRAST = """el => {
  const rgb = s => (s.match(/[\\d.]+/g) || []).map(Number);
  const lum = ([r, g, b]) => [r, g, b].map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  let bg = null;
  for (let node = el; node; node = node.parentElement) {
    const c = rgb(getComputedStyle(node).backgroundColor);
    if (c.length === 3 || (c.length === 4 && c[3] > 0.9)) { bg = c.slice(0, 3); break; }
  }
  bg = bg || [255, 255, 255];
  const fg = rgb(getComputedStyle(el).color).slice(0, 3);
  const [a, b] = [lum(fg), lum(bg)].sort((x, y) => y - x);
  return (a + 0.05) / (b + 0.05);
}"""

# Records, before any page script runs, whether a live region is on the
# page while it is still empty, and when words reach it: a screen reader
# says words that arrive in a region it already knows.
WATCH_LIVE_REGIONS = """() => {
  window.__live = [];
  const regions = () => Array.from(document.querySelectorAll('[role="status"], [aria-live="polite"]'));
  document.addEventListener('DOMContentLoaded', () => {
    for (const region of regions()) window.__live.push({ at: 'loaded', empty: region.textContent.trim() === '' });
    new MutationObserver(() => {
      for (const region of regions()) {
        const text = region.textContent.trim();
        if (text && !window.__live.some(entry => entry.text === text)) window.__live.push({ at: 'later', text });
      }
    }).observe(document.documentElement, { childList: true, subtree: true, characterData: true });
  });
}"""

LOOKS_LIKE_A_BUTTON = """el => {
  const s = getComputedStyle(el);
  const alpha = c => { const p = (c.match(/[\\d.]+/g) || []).map(Number); return p.length === 4 ? p[3] : (p.length === 3 ? 1 : 0); };
  const filled = alpha(s.backgroundColor) > 0;
  const bordered = s.borderStyle !== 'none' && parseFloat(s.borderWidth) > 0 && alpha(s.borderColor) > 0;
  const outlined = s.boxShadow !== 'none';
  return { drawn: filled || bordered || outlined, cursor: s.cursor };
}"""


class Findings:
    """Every check runs; the ones that fail are kept and listed at the end."""

    def __init__(self):
        self.failed = []
        self.passed = 0
        # Which server the checks are run on, written before each one.
        self.server = ""

    def hold(self, what, check):
        what = f"{self.server}: {what}" if self.server else what
        try:
            check()
        except Exception as error:  # an assertion, or the browser's own timeout
            first_line = str(error).strip().splitlines()[0] if str(error).strip() else type(error).__name__
            self.failed.append(f"{what}: {first_line}")
            print(f"FAIL  {what}: {first_line}")
        else:
            self.passed += 1
            print(f"ok    {what}")


def server_env(directory, port):
    env = {k: v for k, v in os.environ.items() if not k.startswith("CORVID_OAUTH_") and k != "CORVID_PUBLIC_URL"}
    env.pop("CORVID_RUNTIME_STATICLIB_OVERRIDE", None)
    env["CORVID_SERVE_DATA_DIR"] = str(directory / STATE)
    # No provider's credentials are passed on: people sign in through
    # `--dev-sign-in`. The server is told its own address all the same, as a
    # server that signs people in through a provider must be.
    env["CORVID_PUBLIC_URL"] = f"http://127.0.0.1:{port}"
    return env


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def listening(command, directory, env, port, what):
    process = subprocess.Popen(command, cwd=directory, env=env)
    for _ in range(600):
        if process.poll() is not None:
            raise RuntimeError(f"{what} exited before listening")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return process, f"http://127.0.0.1:{port}"
        except OSError:
            time.sleep(0.1)
    process.terminate()
    raise TimeoutError(f"{what} did not start listening")


def serve(cli, directory, port):
    """`corvid serve --dev-sign-in` on the project in `directory`."""
    port = port or free_port()
    command = [cli, "serve", "src/main.cor", "--listen", f"127.0.0.1:{port}", "--dev-sign-in"]
    return listening(command, directory, server_env(directory, port), port, "corvid serve")


def serve_built(cli, directory, port):
    """The server `corvid build --target=server` builds from the project in
    `directory`, started with `--dev-sign-in`."""
    port = port or free_port()
    env = server_env(directory, port)
    subprocess.run([cli, "build", "src/main.cor", "--target=server"], cwd=directory, env=env, check=True, stdout=subprocess.DEVNULL)
    binary = directory / "target/server" / ("main_server.exe" if os.name == "nt" else "main_server")
    return listening([str(binary), "--dev-sign-in"], directory, dict(env, CORVID_PORT=str(port)), port, "the built server")


def add(url, name, room, value, bought_on):
    body = json.dumps({"name": name, "room": room, "value": value, "bought_on": bought_on}).encode()
    request = Request(url + "/actions/add_item", body, {"Content-Type": "application/json"})
    with urlopen(request, timeout=20) as answer:
        assert answer.status == 200, answer.status


def sign_in(page, url, name, role, then="/family"):
    page.goto(f"{url}/auth/dev?next={then}")
    page.get_by_role("textbox", name="Name").fill(name)
    page.get_by_role("checkbox", name=role).check()
    page.get_by_role("button", name="Sign in").click()
    page.wait_for_url(url + then)


def shot(page, folder, name):
    if folder:
        page.screenshot(path=str(folder / f"{name}.png"), full_page=True)


def has_viewport(page):
    content = page.evaluate("document.querySelector('meta[name=viewport]')?.content ?? null")
    assert content and "width=device-width" in content, f"{page.url} says no viewport (found {content!r})"


def does_not_scroll_sideways(page):
    wide, shown = page.evaluate("[document.documentElement.scrollWidth, document.documentElement.clientWidth]")
    assert wide <= shown, f"{page.url} is {wide} px wide in a window of {shown} px"


def refuse_the_form(page, url):
    """Send the form with a name and a date only the server refuses."""
    page.goto(url + "/")
    page.get_by_label("Name").fill("x" * 61)
    page.get_by_label("Room").fill("Hall")
    page.get_by_label("Value (EUR)").fill("20")
    page.get_by_label("Purchase date").fill("24/11/2023")
    # The browser's own check holds a text's longest length too. It is set
    # aside here, as for a browser that does not make it, so that the
    # server refuses the name and draws the form again.
    page.locator('form[data-corvid-action="add_item"]').evaluate("form => { form.noValidate = true; }")
    with page.expect_navigation() as sent:
        page.get_by_role("button", name="Add to inventory").click()
    assert sent.value.status == 400, f"a refused form answers 400, got {sent.value.status}"


def check_width(found, browser, url, viewport, shots):
    """What holds at one width: `viewport` is a phone's or a desk's."""
    at = f"{viewport['width']} px"
    narrow = viewport["width"] < 600
    member = browser.new_context(viewport=viewport)
    page = member.new_page()

    # The application's own pages.
    page.goto(url + "/")
    shot(page, shots, f"home-{viewport['width']}")
    found.hold(f"{at}: the home page says its viewport", lambda: has_viewport(page))
    found.hold(f"{at}: the home page does not scroll sideways", lambda: does_not_scroll_sideways(page))

    def table_scrolls_in_its_own_region():
        region = page.get_by_role("region", name="What we own")
        expect(region).to_have_count(1)
        expect(region.get_by_role("table")).to_have_count(1)
        assert region.get_attribute("tabindex") == "0", "the table's region is not in the keyboard's order"
        if narrow:
            inner, shown = region.evaluate("el => [el.scrollWidth, el.clientWidth]")
            assert inner > shown, f"the table ({inner} px) does not scroll inside its region ({shown} px)"
            # A key press first, so focus is shown as it is for a keyboard.
            page.keyboard.press("Tab")
            region.focus()
            ring = region.evaluate("el => { const s = getComputedStyle(el); return s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0; }")
            assert ring, "the focused region shows no focus ring"
            for _ in range(12):
                page.keyboard.press("ArrowRight")
            page.wait_for_function("el => el.scrollLeft > 0", arg=region.element_handle())
            # The last column is reached, not cut off.
            last = region.get_by_role("columnheader", name="Give away")
            last.scroll_into_view_if_needed()
            expect(last).to_be_in_viewport()

    found.hold(f"{at}: a wide table scrolls inside a named region the keyboard reaches", table_scrolls_in_its_own_region)

    # The development sign-in.
    page.goto(url + "/auth/dev?next=/family")
    shot(page, shots, f"sign-in-{viewport['width']}")
    found.hold(f"{at}: the development sign-in says its viewport", lambda: has_viewport(page))
    found.hold(f"{at}: the development sign-in does not scroll sideways", lambda: does_not_scroll_sideways(page))
    sign_in(page, url, "kim", "member")
    shot(page, shots, f"family-{viewport['width']}")
    found.hold(f"{at}: the signed-in page does not scroll sideways", lambda: does_not_scroll_sideways(page))

    def each_rows_button_has_its_own_name():
        for label in ("Count it", "Ask to give away"):
            names = []
            for thing, *_ in THINGS:
                row = page.get_by_role("row").filter(has=page.get_by_role("cell", name=thing, exact=True))
                button = row.locator("button", has_text=label)
                expect(button).to_have_accessible_name(f"{label} {thing}")
                names.append(f"{label} {thing}")
                # The words drawn on the button are still what it shows.
                assert button.inner_text().strip() == label
            assert len(set(names)) == len(THINGS)
            # A person who asks for one by its row gets exactly one.
            expect(page.get_by_role("button", name=f"{label} Lamp", exact=True)).to_have_count(1)

    found.hold(f"{at}: the button in each row is named for its row", each_rows_button_has_its_own_name)

    # A failure page, and a refused form.
    page.goto(url + "/nowhere")
    found.hold(f"{at}: a failure page says its viewport", lambda: has_viewport(page))
    refused = member.new_page()
    refuse_the_form(refused, url)
    shot(refused, shots, f"refused-form-{viewport['width']}")
    found.hold(f"{at}: a refused form says its viewport", lambda: has_viewport(refused))
    found.hold(f"{at}: a refused form does not scroll sideways", lambda: does_not_scroll_sideways(refused))
    refused.close()

    # Asked for approval: the page that says so, and the page that says
    # where it stands.
    page.goto(url + "/family")
    with page.expect_navigation():
        page.get_by_role("row").filter(has=page.get_by_role("cell", name="Television", exact=True)).locator("button", has_text="Ask to give away").click()
    expect(page.get_by_role("heading", name="Sent for approval")).to_be_visible()
    found.hold(f"{at}: the page that says a request was sent for approval says its viewport", lambda: has_viewport(page))
    page.get_by_role("link", name="See where it stands").click()
    expect(page.get_by_role("heading", name="Waiting for approval")).to_be_visible()
    found.hold(f"{at}: the page that says where a request stands says its viewport", lambda: has_viewport(page))

    # The person who approves.
    parent = browser.new_context(viewport=viewport)
    approvals = parent.new_page()
    sign_in(approvals, url, "mum", "parent", then="/__approvals")
    shot(approvals, shots, f"approvals-{viewport['width']}")
    found.hold(f"{at}: the approvals page says its viewport", lambda: has_viewport(approvals))
    found.hold(f"{at}: the approvals page does not scroll sideways", lambda: does_not_scroll_sideways(approvals))
    approve = approvals.get_by_role("button", name="Approve")
    deny = approvals.get_by_role("button", name="Deny")

    def approve_and_deny_look_like_buttons():
        for name, button in (("Approve", approve), ("Deny", deny)):
            look = button.evaluate(LOOKS_LIKE_A_BUTTON)
            assert look["drawn"], f"{name} has no background, border or outline: it reads as plain text"
            assert look["cursor"] == "pointer", f"{name} shows the cursor `{look['cursor']}`"

    found.hold(f"{at}: Approve and Deny look like buttons", approve_and_deny_look_like_buttons)

    def readable(scheme):
        def check():
            approvals.emulate_media(color_scheme=scheme)
            approvals.wait_for_timeout(SETTLED_MS)
            for name, button in (("Approve", approve), ("Deny", deny)):
                ratio = button.evaluate(CONTRAST)
                assert ratio >= 4.5, f"{name} is at {ratio:.2f}:1 in {scheme}, below 4.5:1"
            approvals.emulate_media(color_scheme="light")
        return check

    for scheme in ("light", "dark"):
        found.hold(f"{at}: Approve and Deny read at 4.5:1 in {scheme}", readable(scheme))

    def decided_from_the_keyboard():
        approvals.locator("body").focus()
        reached = []
        for _ in range(8):
            approvals.keyboard.press("Tab")
            reached.append(approvals.evaluate("document.activeElement.textContent.trim()"))
            if reached[-1] == "Deny":
                break
        assert "Approve" in reached and reached[-1] == "Deny", f"Tab reaches {reached}"
        shown = deny.evaluate("el => { const s = getComputedStyle(el); return s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0; }")
        assert shown, "the focused Deny shows no focus ring"
        with approvals.expect_navigation():
            approvals.keyboard.press("Enter")
        expect(approvals.get_by_role("heading", name="Denied")).to_be_visible()

    found.hold(f"{at}: Deny is reached with Tab and pressed with Enter", decided_from_the_keyboard)
    found.hold(f"{at}: the page that says what was decided says its viewport", lambda: has_viewport(approvals))
    parent.close()
    member.close()


def check_what_is_said(found, browser, url, shots):
    """What a screen reader is told after a form is sent, and on a refused form as it is corrected."""
    context = browser.new_context(viewport=DESK)
    context.add_init_script(f"({WATCH_LIVE_REGIONS})()")
    page = context.new_page()
    page.goto(url + "/")

    found.hold("every page has a live region, empty until there is something to say", lambda: (
        expect(page.locator('main [aria-live="polite"]').first).to_be_attached(),
        expect(page.locator('main [aria-live="polite"]').first).to_be_empty(),
    ))

    # The form, sent from the keyboard alone.
    page.get_by_label("Name").fill("Wool Blanket")
    page.get_by_label("Room").fill("Bedroom")
    page.get_by_label("Value (EUR)").fill("45")
    page.get_by_label("Purchase date").fill("2020-01-05")
    with page.expect_navigation():
        page.keyboard.press("Enter")
    page.wait_for_load_state("load")
    expect(page.get_by_role("cell", name="Wool Blanket", exact=True)).to_be_visible()

    def a_sent_form_says_so():
        said = page.locator("[data-corvid-notice]").filter(has_text="Add to inventory")
        expect(said).to_have_text("Add to inventory: done.")
        expect(said).to_be_visible()
        # A polite live region, and not one more "status" beside the
        # application's own.
        expect(said).to_have_attribute("aria-live", "polite")
        assert page.get_by_role("status").count() == 0, "the page's live region is found as a status, beside any the application wrote"
        live = page.evaluate("window.__live")
        assert {"at": "loaded", "empty": True} in live, f"no live region was on the page, empty, when it loaded: {live}"
        assert any(entry.get("at") == "later" and entry.get("text") == "Add to inventory: done." for entry in live), f"the words did not arrive in the region after the page loaded: {live}"
        assert page.url == url + "/", f"the address keeps a mark of the notice: {page.url}"

    found.hold("a form that was sent says so in a live region", a_sent_form_says_so)
    shot(page, shots, "sent-form")

    def focus_returns_to_what_sent_the_form():
        where = page.evaluate("({ tag: document.activeElement.tagName, name: document.activeElement.getAttribute('name'), inForm: !!document.activeElement.closest('form[data-corvid-action=\"add_item\"]') })")
        assert where["inForm"] and where["name"] == "bought_on", f"focus is on {where}, not on the field the form was sent from"

    found.hold("after a form is sent, focus is on the control that sent it", focus_returns_to_what_sent_the_form)

    def a_notice_is_said_once():
        page.reload()
        page.wait_for_load_state("load")
        page.wait_for_timeout(400)
        assert page.locator("[data-corvid-notice]").filter(has_text="done").count() == 0, "the notice is said again when the page is loaded again"

    found.hold("a notice is said once, not again when the page is loaded again", a_notice_is_said_once)

    def a_rows_button_says_so_and_keeps_its_place():
        row = page.get_by_role("row").filter(has=page.get_by_role("cell", name="Stand Mixer", exact=True))
        row.locator("button", has_text="Count it").focus()
        with page.expect_navigation():
            page.keyboard.press("Enter")
        page.wait_for_load_state("load")
        expect(page.locator("[data-corvid-notice]").filter(has_text="Count it")).to_have_text("Count it: done.")
        focused = page.evaluate("document.activeElement.closest('tr')?.cells[0].textContent.trim() + '|' + document.activeElement.textContent.trim()")
        assert focused == "Stand Mixer|Count it", f"focus is on {focused!r}, not on the button that was pressed"

    found.hold("a row's button that was pressed says so, and focus stays on that row's button", a_rows_button_says_so_and_keeps_its_place)

    def a_notice_reads_at_contrast(scheme):
        def check():
            page.emulate_media(color_scheme=scheme)
            page.wait_for_timeout(SETTLED_MS)
            said = page.locator("[data-corvid-notice]").filter(has_text="done").first
            ratio = said.evaluate(CONTRAST)
            assert ratio >= 4.5, f"the notice is at {ratio:.2f}:1 in {scheme}"
            button = page.locator("td button").first
            ratio = button.evaluate(CONTRAST)
            assert ratio >= 4.5, f"a row's button is at {ratio:.2f}:1 in {scheme}"
            page.emulate_media(color_scheme="light")
        return check

    for scheme in ("light", "dark"):
        found.hold(f"the notice and a row's button read at 4.5:1 in {scheme}", a_notice_reads_at_contrast(scheme))

    # A refused form.
    refuse_the_form(page, url)
    name = page.get_by_label("Name")
    date = page.get_by_label("Purchase date")

    def a_refused_form_is_still_good():
        expect(page.get_by_role("heading", level=1)).to_have_text("Add item: two things to fix")
        expect(name).to_be_focused()
        for field, key in ((name, "name"), (date, "bought_on")):
            expect(field).to_have_attribute("aria-invalid", "true")
            sentence = page.locator(f"#corvid-refused-{key}").inner_text().strip()
            expect(field).to_have_accessible_description(sentence)
            expect(page.locator(f'a[href="#corvid-field-{key}"]')).to_be_visible()

    found.hold("a refused form counts what to fix, starts on the first refused field and describes each", a_refused_form_is_still_good)
    shot(page, shots, "refused-form-before-editing")

    def a_corrected_field_loses_its_mark():
        name.fill("Lantern")
        expect(name).not_to_have_attribute("aria-invalid", "true")
        expect(page.locator("#corvid-refused-name")).to_have_count(0)
        expect(page.locator('a[href="#corvid-field-name"]')).to_have_count(0)
        expect(name).to_have_accessible_description("")
        expect(page.get_by_role("heading", level=1)).to_have_text("Add item: one thing to fix")
        expect(page).to_have_title("Add item: one thing to fix")
        # The field nobody touched keeps its mark.
        expect(date).to_have_attribute("aria-invalid", "true")
        expect(page.locator("#corvid-refused-bought_on")).to_be_visible()
        date.fill("2023-11-24")
        expect(date).not_to_have_attribute("aria-invalid", "true")
        expect(page.locator("#corvid-refused-bought_on")).to_have_count(0)
        expect(page.get_by_role("heading", level=1)).to_have_text("Add item")
        expect(page.locator("main ul")).to_have_count(0)

    found.hold("a field corrected on a refused form loses its mark, its sentence and its line in the list", a_corrected_field_loses_its_mark)
    shot(page, shots, "refused-form-after-editing")

    def the_browsers_own_refusal_leaves_no_stale_mark():
        # What the tester did: both refused fields corrected, then a value
        # the browser itself refuses, so nothing is sent.
        page.get_by_label("Value (EUR)").fill("0")
        page.get_by_role("button", name="Add to inventory").click()
        page.wait_for_timeout(300)
        expect(page.get_by_role("heading", level=1)).to_have_text("Add item")
        assert page.locator('[aria-invalid="true"]').count() == 0, "a field that is now valid is still marked invalid"
        assert page.locator(".corvid-refused").count() == 0, "an old sentence is still on the page"

    found.hold("when the browser then refuses another field, no old mark is left", the_browsers_own_refusal_leaves_no_stale_mark)

    def the_corrected_form_goes_back_to_its_page():
        page.get_by_label("Value (EUR)").fill("15")
        with page.expect_navigation() as sent:
            page.get_by_role("button", name="Add to inventory").click()
        page.wait_for_load_state("load")
        # The page the form was first on, not the address it was drawn
        # again at, which answers 405.
        assert sent.value.status == 200, f"the corrected form landed on a page answering {sent.value.status}: {page.url}"
        expect(page.get_by_role("cell", name="Lantern", exact=True)).to_be_visible()
        expect(page.locator("[data-corvid-notice]").filter(has_text="Add to inventory")).to_have_text("Add to inventory: done.")
        assert page.url == url + "/", page.url

    found.hold("a form corrected after a refusal is accepted, goes back to its page and says so", the_corrected_form_goes_back_to_its_page)

    def the_corrected_form_keeps_its_place():
        page.goto(url + "/twice")
        second = page.locator('section[aria-labelledby="again"] form')
        second.get_by_label("Name").fill("Kettle")
        second.get_by_label("Room").fill("Kitchen")
        second.get_by_label("Value (EUR)").fill("30")
        second.get_by_label("Purchase date").fill("24/11/2023")
        second.evaluate("form => { form.noValidate = true; }")
        with page.expect_navigation() as sent:
            second.get_by_role("button").click()
        assert sent.value.status == 400, f"the date is refused, got {sent.value.status}"
        page.get_by_label("Purchase date").fill("2023-11-24")
        with page.expect_navigation():
            page.keyboard.press("Enter")
        page.wait_for_load_state("load")
        expect(page.locator("[data-corvid-notice]").filter(has_text="Add to inventory")).to_have_text("Add to inventory: done.")
        assert page.evaluate("document.activeElement.closest('section')?.getAttribute('aria-labelledby') === 'again'"), "focus is not in the second form, which was the one corrected"

    found.hold("the second of two forms, corrected after a refusal, has the focus again", the_corrected_form_keeps_its_place)

    context.close()


# The element that reaches furthest past the window's right edge, outside a
# box that scrolls by itself (a table's region, `pre`), or nothing.
WIDEST = """() => {
  let worst = null;
  for (const el of document.body.querySelectorAll('*')) {
    if (el.closest('[data-corvid-table], pre')) continue;
    const right = el.getBoundingClientRect().right;
    if (right > document.documentElement.clientWidth + 0.5 && (!worst || right > worst.right)) worst = { tag: el.tagName.toLowerCase(), right: Math.round(right) };
  }
  return worst;
}"""


def no_long_word_widens_the_page(page):
    """The page is no wider than its window, and the failure names what is."""
    wide, shown = page.evaluate("[document.documentElement.scrollWidth, document.documentElement.clientWidth]")
    worst = page.evaluate(WIDEST)
    past = f"; a `{worst['tag']}` reaches {worst['right']} px" if worst else ""
    assert wide <= shown, f"{page.url} is {wide} px wide in a window of {shown} px{past}"


def check_long_words(found, browser, url, viewport, shots):
    """A word longer than the window (a path, a token, an address) is
    wrapped where it is drawn, so no page scrolls sideways because of its
    text (readiness item 756)."""
    at = f"{viewport['width']} px"
    context = browser.new_context(viewport=viewport)
    page = context.new_page()

    # The development sign-in names the file its users are kept in, and the
    # path of that file is one long word.
    page.goto(url + "/auth/dev?next=/family")
    shot(page, shots, f"sign-in-long-path-{viewport['width']}")

    def the_sign_in_shows_a_long_path():
        expect(page.locator("main")).to_contain_text(STATE)

    found.hold(f"{at}: the development sign-in names a file whose path is one long word", the_sign_in_shows_a_long_path)
    found.hold(f"{at}: the development sign-in is not widened by that path", lambda: no_long_word_widens_the_page(page))

    # A page that shows a long word in each place a program puts text.
    page.goto(url + "/long-words")
    shot(page, shots, f"long-words-{viewport['width']}")
    found.hold(f"{at}: a page of long words does not scroll sideways", lambda: no_long_word_widens_the_page(page))

    def the_word_is_wrapped_and_all_there():
        for what, where in (("a heading", "main > h1"), ("a paragraph", "main > h1 + p"), ("`code`", "main p code"), ("a link", "main li a"), ("a card's title", "section section h2"), ("a card's text", "section section p")):
            drawn = page.locator(where).first
            expect(drawn).to_have_text(LONG_WORD)
            # An inline box has no width of its own to be wider than.
            lines, inner, shown = drawn.evaluate("el => [el.getClientRects().length, el.scrollWidth, el.clientWidth]")
            box = drawn.bounding_box()
            assert inner <= shown + 1, f"{what} is {inner} px of words in a box of {shown} px, so some are cut off or drawn past it"
            # Wrapped, it is drawn on more lines than one: an inline box
            # has a rectangle for each line, and a block grows taller.
            line = drawn.evaluate("el => parseFloat(getComputedStyle(el).lineHeight) || parseFloat(getComputedStyle(el).fontSize) * 1.2")
            assert lines > 1 or box["height"] > 1.5 * line, f"{what} draws its word on one line, {box['width']:.0f} px wide"

    found.hold(f"{at}: a long word is wrapped where it is drawn, and none of it is cut off", the_word_is_wrapped_and_all_there)

    def a_table_keeps_its_word_whole_and_scrolls_in_its_region():
        # A table may be as wide as it needs, in a box of its own that
        # scrolls: a cell's word is not broken to fit, and the page stays.
        region = page.get_by_role("region", name="Tokens")
        cell = region.get_by_role("cell", name=LONG_WORD, exact=True)
        expect(cell).to_have_count(1)
        inner, shown = region.evaluate("el => [el.scrollWidth, el.clientWidth]")
        assert inner > shown, f"the table ({inner} px) does not scroll inside its region ({shown} px)"
        line = cell.evaluate("el => parseFloat(getComputedStyle(el).lineHeight)")
        height = cell.evaluate("el => el.clientHeight - parseFloat(getComputedStyle(el).paddingTop) - parseFloat(getComputedStyle(el).paddingBottom)")
        assert height < 1.5 * line, f"the cell's word is broken over lines ({height:.0f} px tall, a line is {line:.0f} px)"

    found.hold(f"{at}: a long word in a table's cell scrolls the table in its region, not the page", a_table_keeps_its_word_whole_and_scrolls_in_its_region)

    # A form that holds a long word, refused with a sentence that has one.
    page.get_by_label("Address").fill(LONG_WORD)
    # Set the browser's own check aside, so the server refuses the form.
    page.locator('form[data-corvid-action="add_link"]').evaluate("form => { form.noValidate = true; }")
    with page.expect_navigation() as sent:
        page.get_by_role("button", name="Add link").click()

    def the_refusal_shows_the_word():
        assert sent.value.status == 400, f"a refused form answers 400, got {sent.value.status}"
        expect(page.get_by_label("Address")).to_have_value(LONG_WORD)
        expect(page.locator("#corvid-refused-address")).to_contain_text(LONG_WORD)

    found.hold(f"{at}: a refused form holds the long word it was sent and says one in its sentence", the_refusal_shows_the_word)
    shot(page, shots, f"refused-long-word-{viewport['width']}")
    found.hold(f"{at}: a refused form with a long word does not scroll sideways", lambda: no_long_word_widens_the_page(page))

    def the_refused_field_keeps_its_room():
        # A form of one field is the field with its button at its end. The
        # sentence goes under them: in their row it took the field's room.
        form = page.locator("form").filter(has=page.get_by_label("Address"))
        field, said, button, around = (drawn.bounding_box() for drawn in (page.get_by_label("Address"), page.locator("#corvid-refused-address"), form.get_by_role("button", name="Add link"), form))
        assert field["width"] >= around["width"] / 2, f"the refused field is {field['width']:.0f} px wide in a form of {around['width']:.0f} px"
        assert said["y"] >= field["y"] + field["height"], "the refused field's sentence is drawn beside or over the field, not under it"
        assert abs((button["y"] + button["height"]) - (field["y"] + field["height"])) <= 1, "the button is not on the field's line"

    found.hold(f"{at}: a refused field of a one-field form keeps its room, with its sentence under it", the_refused_field_keeps_its_room)
    context.close()


# What is pressed on the page and is under 44 px in either direction. A box
# or a dot is measured by its label, which is pressed too.
TOO_SMALL = """() => [...document.querySelectorAll("button, select, textarea, input:not([type=hidden])")]
    .map(el => el.matches("[type=checkbox], [type=radio]") ? el.closest("label") ?? el : el)
    .map(el => [el.innerText?.trim() || el.name || el.tagName, el.getBoundingClientRect()])
    .filter(([, box]) => box.width > 0 && (box.height < 43.5 || box.width < 43.5))
    .map(([name, box]) => name + " (" + Math.round(box.width) + " by " + Math.round(box.height) + ")")"""


def check_under_a_finger(found, browser, url, shots):
    """What is pressed is large enough for a finger, and is not made larger for a mouse."""
    finger = browser.new_context(viewport=PHONE, has_touch=True, is_mobile=True)
    page = finger.new_page()

    def large_enough(what):
        def check():
            small = page.evaluate(TOO_SMALL)
            assert not small, f"{what}: under 44 px: {', '.join(small)}"
        return check

    page.goto(url + "/")
    assert page.evaluate("matchMedia('(pointer: coarse)').matches"), "the browser does not stand in for a finger"
    shot(page, shots, "home-under-a-finger")
    found.hold("a finger: the home page's buttons and fields", large_enough("the home page"))
    found.hold("a finger: the home page does not scroll sideways", lambda: does_not_scroll_sideways(page))
    page.goto(url + "/auth/dev?next=/family")
    found.hold("a finger: the development sign-in", large_enough("the development sign-in"))
    sign_in(page, url, "ida", "member")
    shot(page, shots, "family-under-a-finger")
    found.hold("a finger: the signed-in page", large_enough("the signed-in page"))
    refuse_the_form(page, url)
    found.hold("a finger: a refused form", large_enough("a refused form"))
    finger.close()

    desk = browser.new_context(viewport=DESK)
    page = desk.new_page()
    page.goto(url + "/")

    def a_mouse_keeps_its_size():
        height = page.locator("td button").first.bounding_box()["height"]
        assert height < 40, f"a row's button is {height} px high for a mouse"

    found.hold("a mouse: a row's button keeps its size", a_mouse_keeps_its_size)
    desk.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", type=Path, required=True, help="the corvid binary to serve and build with")
    parser.add_argument("--channel", default="chromium", help="the browser channel to drive")
    parser.add_argument("--port", type=int, help="the port to serve on (a free one when left out)")
    parser.add_argument("--screenshots", type=Path, help="a folder to save a screenshot of each page in")
    args = parser.parse_args()
    cli = str(args.cli.resolve())
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    found = Findings()
    for server, start in (("corvid serve", serve), ("the built server", serve_built)):
        found.server = server
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src").mkdir()
            (root / STATE).mkdir()
            (root / "src/main.cor").write_text(PROGRAM)
            for step in (["migrate", "plan", "src/main.cor"], ["migrate", "up", "--program", "src/main.cor"]):
                subprocess.run([cli, *step], cwd=root, check=True, stdout=subprocess.DEVNULL)
            process, url = start(cli, root, args.port)
            shots = args.screenshots / ("serve" if start is serve else "built") if args.screenshots else None
            if shots:
                shots.mkdir(parents=True, exist_ok=True)
            try:
                for thing in THINGS:
                    add(url, *thing)
                with sync_playwright() as playwright:
                    browser = playwright.chromium.launch(channel=args.channel)
                    try:
                        for viewport in (PHONE, DESK):
                            check_width(found, browser, url, viewport, shots)
                            check_long_words(found, browser, url, viewport, shots)
                        check_under_a_finger(found, browser, url, shots)
                        check_what_is_said(found, browser, url, shots)
                    finally:
                        browser.close()
            finally:
                process.terminate()
                process.wait(timeout=10)
    if found.failed:
        print(f"\n{len(found.failed)} of {len(found.failed) + found.passed} checks failed:")
        for failure in found.failed:
            print(f"  - {failure}")
        sys.exit(1)
    print(f"generated pages: all {found.passed} checks hold on corvid serve and on the built server, at a phone's width and a desk's, for a keyboard and in the accessibility tree")


if __name__ == "__main__":
    main()
