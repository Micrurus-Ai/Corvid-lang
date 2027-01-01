"""The look Corvid gives a page, measured in a browser.

AGENTS.md ("Accessible by default") promises that the built-in look keeps
text at readable contrast in light and dark, and shows where focus is. This
draws the elements `std:ui` writes with `page-look.css` and holds it to these:

- text, placeholders included, is at 4.5:1 or more against what is behind it;
- a focused control has an outline at 3:1 or more, which high-contrast mode
  keeps (it removes shadows);
- a link in a sentence is underlined, so it is told from the words around
  it by more than its colour, and a link in a page's navigation is not;
- a button is drawn as a button, a filled shape, and not as words alone
  (the controls of a card in `ui.card_columns` are the one exception);
- a table's scrolling region shows focus, and takes no room for the
  page's live region while that is empty;
- a word longer than the window (a path, a token, an address) is wrapped
  wherever the look draws text, so the page is never wider than its window,
  at a phone's width and a desk's; a table keeps its words whole and
  scrolls in its own region;
- a table wider than its room is shaded at each edge it goes on past, and
  at no other;
- a refused field of a one-field form keeps its room, with its sentence
  under it.

It needs no Corvid binary. It checks the stylesheet, not a served page.

    python scripts/verify_page_look.py [--channel msedge]
"""
import argparse
from pathlib import Path

from playwright.sync_api import sync_playwright

LOOK = Path(__file__).resolve().parents[1] / "crates/corvid-runtime/src/page-look.css"

# One of each element whose text the stylesheet colours, in the shapes
# std/ui.cor writes.
PAGE = """<header>Site</header><main><h1>Board</h1><p>Tell the board what changed.</p><h4>Minor</h4><small>3 points</small>
<a href="#">A link</a><p>Read <a href="#" id="in-a-sentence">the guide</a> before you start.</p><nav aria-label="Pages"><a href="#" id="in-navigation">Home</a></nav><figure><svg width="9" height="9"></svg><figcaption>Figure words</figcaption></figure>
<div role="region" aria-label="Orders" tabindex="0" data-corvid-table><table><caption>Orders</caption><thead><tr><th>Name</th><th>Do</th></tr></thead><tbody><tr><td>Cell</td><td><form method="post"><button type="submit" id="in-a-row">Ask to give away</button></form></td></tr></tbody></table></div><p aria-live="polite" aria-atomic="true" data-corvid-notice tabindex="-1">Add to inventory: done.</p><dl><dt>When</dt><dd>Today</dd></dl>
<section><h2>Column</h2><section><h2>Card</h2><p>Planned, position 1</p><mark>Selected</mark><form method="post"><button type="submit">Move</button></form></section></section>
<span data-corvid-tag="blue">Feature</span><span data-corvid-tag="green">Research</span><span data-corvid-tag="amber">Fix</span><span data-corvid-tag="violet">Other</span><span data-corvid-tag="grey">Chore</span>
<abbr data-corvid-avatar title="Ada Reyes">AR</abbr>
<div data-corvid-card-columns><section><h2>Planned</h2><section><h3>Card two</h3><mark>Selected</mark><form><button type="submit">Take</button></form></section></section></div>
<form><label>Title<input name="t" placeholder="A title"></label><label>Note<input name="n"></label><button type="submit">Save</button></form>
<form><label>Search<input name="q"></label><button type="submit">Go</button></form>
<form><label>Booking date<input type="date" name="d"></label></form>
<form><label>Ask<textarea data-corvid-grows name="a"></textarea></label><button type="submit">Send</button></form>
<label><input type="checkbox">editor</label><p role="alert">Refused</p><p role="status">Saved</p><details><summary>More</summary>x</details>
<section data-corvid-activity><ol><li><article><h3>Moved</h3><p>Ada</p><dl><dt>By</dt><dd>Ada</dd></dl><p><button data-decision="confirm">Confirm</button> <button>Decline</button></p></article></li></ol></section></main><footer>Foot</footer>"""

# Every piece of drawn text with its WCAG contrast against the colours
# behind it, a see-through background blended with what is under it. Text at
# size 0 is a button's name kept for a screen reader, so it is not drawn.
COLOURS = r"""
 const P = s => { const n=(s.match(/[\d.]+/g)||[]).map(Number); return [n[0],n[1],n[2],n.length>3?n[3]:1]; };
 const over = (t,b) => [0,1,2].map(i => t[i]*t[3]+b[i]*(1-t[3])).concat(1);
 const lum = c => c.slice(0,3).map(v=>{v/=255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4}).reduce((s,v,i)=>s+v*[.2126,.7152,.0722][i],0);
 const ratio = (a,b) => { const [x,y]=[lum(a),lum(b)].sort((p,q)=>q-p); return (x+.05)/(y+.05); };
 const back = el => { const L=[]; for(let n=el;n;n=n.parentElement) L.push(P(getComputedStyle(n).backgroundColor)); return L.reverse().reduce((b,c)=>over(c,b),[255,255,255,1]); };
"""
TEXT = "() => {" + COLOURS + r"""
 const out = [], walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
 while (walk.nextNode()) {
  const text = walk.currentNode.data.trim(), el = walk.currentNode.parentElement, style = getComputedStyle(el);
  if (!text || style.fontSize === "0px") continue;
  const behind = back(el);
  out.push([ratio(over(P(style.color), behind), behind), el.tagName.toLowerCase(), text]);
 }
 for (const el of document.querySelectorAll("[placeholder]")) {
  const behind = back(el);
  out.push([ratio(over(P(getComputedStyle(el, "::placeholder").color), behind), behind), "placeholder", el.placeholder]);
 }
 return out;
}"""
# The outline of the focused control against the page it is drawn on, or 0
# when it has none.
FOCUS = "el => {" + COLOURS + r"""
 const style = getComputedStyle(el);
 if (style.outlineStyle === "none" || parseFloat(style.outlineWidth) < 2) return 0;
 const behind = back(el.parentElement);
 return ratio(over(P(style.outlineColor), behind), behind);
}"""


def problems(page, scheme):
    page.set_content(f"<!doctype html><html lang=en><head><style>{LOOK.read_text(encoding='utf-8')}</style></head><body>{PAGE}</body></html>")
    texts = page.evaluate(TEXT)
    assert len(texts) > 30, "the page drew too little text to judge the look by"
    found = [f"{scheme}: `{text}` ({tag}) is at {ratio:.2f}:1, below 4.5:1" for ratio, tag, text in sorted(texts) if ratio < 4.5]
    for what in ("input[name=t]", "input[name=q]", "textarea", "input[type=checkbox]", "summary", "a", "form:has(label) button", "[data-corvid-table]", "#in-a-row"):
        control = page.locator(what).first
        # A key press first, so a button shows focus as it does for a keyboard.
        page.keyboard.press("Tab")
        control.focus()
        ratio = control.evaluate(FOCUS)
        if ratio < 3:
            found.append(f"{scheme}: `{what}` shows focus at {ratio:.2f}:1, below 3:1 (0 is no outline)")
    # A button is told from the text beside it before the pointer is on it:
    # it has a fill. Approve and Deny on the approvals page, and a button in
    # a table's row, read as plain words before (readiness item 705).
    plain = page.evaluate(r"""() => Array.from(document.querySelectorAll('button'))
        .filter(b => !b.closest('[data-corvid-card-columns]'))
        .filter(b => { const s = getComputedStyle(b); const a = (s.backgroundColor.match(/[\d.]+/g) || []).map(Number);
                       return (a.length === 4 && a[3] === 0) && s.boxShadow === 'none' && (s.borderStyle === 'none' || parseFloat(s.borderWidth) === 0); })
        .map(b => b.textContent.trim())""")
    if plain:
        found.append(f"{scheme}: these buttons are drawn as words alone, with no fill, border or outline: {plain}")
    # The page's live region takes no room while it has nothing to say, and
    # is on the page all the same, which is what makes its words be said.
    empty = page.evaluate("""() => { const p = document.createElement('p'); p.setAttribute('aria-live', 'polite'); p.setAttribute('data-corvid-notice', '');
        document.querySelector('main').prepend(p); const r = [getComputedStyle(p).display, p.getBoundingClientRect().height]; p.remove(); return r; }""")
    if empty[0] == "none" or empty[1] != 0:
        found.append(f"{scheme}: the empty live region is drawn `{empty[0]}` and {empty[1]} px tall; it must be on the page and take no room")
    # A link in a sentence is told from the words around it by more than its
    # colour (WCAG 1.4.1), so it is underlined. A link in a page's navigation
    # stands on its own and is not.
    underline = "el => getComputedStyle(el).textDecorationLine"
    if "underline" not in page.locator("#in-a-sentence").evaluate(underline):
        found.append(f"{scheme}: a link in a sentence is not underlined, so only its colour tells it from the words around it")
    if page.locator("#in-navigation").evaluate(underline) != "none":
        found.append(f"{scheme}: a link in a page's navigation is underlined before it is pointed at")
    # A date field's calendar button is reached by Tab after its day, month
    # and year. The field holds focus but no longer matches `:focus`, so it
    # must still show where focus is.
    date = page.locator("input[type=date]")
    date.focus()
    on_button = "el => document.activeElement === el && !el.matches(':focus')"
    for _ in range(5):
        if date.evaluate(on_button):
            break
        page.keyboard.press("Tab")
    if not date.evaluate(on_button):
        found.append(f"{scheme}: Tab never reached the date field's calendar button")
    else:
        ratio = date.evaluate(FOCUS)
        if ratio < 3:
            found.append(f"{scheme}: a date field shows focus on its calendar button at {ratio:.2f}:1, below 3:1 (0 is no outline)")
    return found


# A word no browser breaks between two letters unless the look says so: a
# token, an address or a file's path is one.
W = "0123456789abcdef" * 12 + "01234567"
# What `ui.row`, `ui.stack` and `ui.grid` write (std/ui.cor).
ROW = '<div style="display:flex;flex-wrap:wrap;align-items:center;gap:1rem">'
STACK = '<div style="display:flex;flex-direction:column;gap:1rem">'
GRID = '<div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,16rem),1fr));gap:1rem">'


def in_a_table(cell):
    return f'<div role="region" aria-label="Orders" tabindex="0" data-corvid-table><table><caption>Orders</caption><thead><tr><th>Name</th><th>Note</th></tr></thead><tbody><tr><td>Lamp</td><td>{cell}</td></tr></tbody></table></div>'


# Each place the look draws text, holding the long word.
LONG_WORD_SHAPES = {
    "a paragraph": f"<main><p>{W}</p></main>",
    "`code` in a paragraph": f"<main><p>Kept in <code>{W}</code> until it is used.</p></main>",
    "a heading": f"<main><h1>{W}</h1><h2>{W}</h2><h4>{W}</h4></main>",
    "the line under a title": f"<main><h1>Title</h1><p>{W}</p></main>",
    "a list": f"<main><ul><li>{W}</li></ul><ol><li><a href='#'>{W}</a></li></ol></main>",
    "a list of terms": f"<main><dl><dt>{W}</dt><dd>{W}</dd></dl></main>",
    "a link": f"<main><p><a href='#'>https://example.com/{W}</a></p></main>",
    "preformatted text": f"<main><pre>{W}</pre></main>",
    "a table's cell": f"<main>{in_a_table(W)}</main>",
    "a card": f"<main><section><h2>Column</h2><section><h3>{W}</h3><p>{W}</p></section></section></main>",
    "columns of cards": f'<main><div data-corvid-card-columns><section><h2>{W}</h2><section><h3>{W}</h3><p>x</p><mark>{W}</mark><form><button type="submit">Take</button></form></section></section></div></main>',
    "a card with rows": f'<main><div data-corvid-card-columns><section><h2>Planned</h2><section>{ROW}<span data-corvid-tag="blue">Feature</span><small>{W}</small></div><h3>Card</h3>{ROW}<small>{W}</small><abbr data-corvid-avatar title="A">AR</abbr></div></section></section></div></main>',
    "a stack": f"<main>{STACK}<p>{W}</p><span>{W}</span></div></main>",
    "a row": f"<main>{ROW}<p>{W}</p><span>{W}</span><strong>ok</strong></div></main>",
    "a grid": f"<main>{GRID}<p>{W}</p><section><h2>{W}</h2></section></div></main>",
    "a field's label": f"<main><form><label>{W}<input name='a'></label><label>B<input name='b'></label><button type='submit'>Save</button></form></main>",
    "a sentence under a field": f"<main><form><label>Name<input name='a'></label><p class='corvid-refused'>{W}</p><p><small>{W}</small></p><label>B<input name='b'></label><button type='submit'>Save</button></form></main>",
    "a form of one field": f"<main><form><label>{W}<input name='q'></label><button type='submit'>Go</button></form></main>",
    "what a field holds": f"<main><form><label>Name<input name='a' value='{W}'></label><label>B<textarea name='b'>{W}</textarea></label><label>Pick<select name='s'><option>{W}</option></select></label><button type='submit'>Save</button></form><form><label>Q<input name='q' value='{W}'></label><button type='submit'>Go</button></form></main>",
    "a checkbox's label": f"<main><label><input type='checkbox'>{W}</label></main>",
    "a button": f"<main><button>{W}</button><form><button type='submit'>{W}</button></form></main>",
    "a group of choices": f"<main><form><fieldset><legend>{W}</legend><label><input type='radio' name='r'>{W}</label></fieldset><label>B<input name='b'></label><button>Save</button></form></main>",
    "a tag": f"<main><span data-corvid-tag='blue'>{W}</span></main>",
    "a mark": f"<main><p><mark>{W}</mark></p></main>",
    "what the page says": f"<main><p aria-live='polite' data-corvid-notice>{W}</p><p role='alert'>{W}</p><p role='status'>{W}</p></main>",
    "what was just done": f"<main><div data-corvid-outcome><strong>{W}</strong><span>{W}</span></div></main>",
    "a disclosure": f"<main><details open><summary>{W}</summary>{W}</details></main>",
    "a figure's caption": f"<main><figure><svg width='9' height='9'></svg><figcaption>{W}</figcaption></figure></main>",
    "a side panel": f"<main><div data-corvid-side-panel><aside aria-label='Side'><section><h2>{W}</h2><form><label>{W}<input name='q'></label><button>Go</button></form><p>{W}</p></section></aside><div><p>{W}</p><h2>{W}</h2></div></div></main>",
    "an activity history": f"<main><section data-corvid-activity><ol><li><article><h3>{W}</h3><p>{W}</p><dl><dt>By</dt><dd>{W}</dd></dl><p><button data-decision='confirm'>Confirm</button> <button>Decline</button></p></article></li></ol></section></main>",
    "a dialog": f"<main><dialog open><p>{W}</p></dialog></main>",
    "text in no element of its own": f"<main><blockquote>{W}</blockquote><div>{W}</div><span>{W}</span></main>",
    "a page's header, navigation and footer": f"<header>{W}</header><main><nav><a href='#'>{W}</a></nav></main><footer>{W}</footer>",
}
# A table of ordinary words, wider than a phone.
ORDINARY_TABLE = in_a_table("Good, with a few marks along the front edge and one on the left side")


def long_word_problems(browser):
    """A word longer than the window is wrapped where it is drawn, so the
    page is never wider than its window; a table keeps its words whole and
    scrolls in its own region (readiness item 756)."""
    found = []
    head = f"<!doctype html><html lang=en><head><meta name=viewport content='width=device-width, initial-scale=1'><style>{LOOK.read_text(encoding='utf-8')}</style></head>"
    for width in (320, 375, 1280):
        page = browser.new_page(viewport={"width": width, "height": 800})
        for name, shape in LONG_WORD_SHAPES.items():
            page.set_content(f"{head}<body>{shape}</body></html>")
            wide, shown = page.evaluate("[document.documentElement.scrollWidth, document.documentElement.clientWidth]")
            if wide > shown:
                found.append(f"a long word in {name} makes the page {wide} px wide in a window of {shown} px")
        # A table is as wide as its words need and scrolls in its region:
        # its words are laid out as they are with no wrapping rule at all.
        page.set_content(f"{head}<body><main>{ORDINARY_TABLE}</main></body></html>")
        measure = "() => { const table = document.querySelector('table'); return [table.scrollWidth, table.offsetHeight]; }"
        with_the_look = page.evaluate(measure)
        page.add_style_tag(content="table, table * { overflow-wrap: normal !important; }")
        if with_the_look != page.evaluate(measure):
            found.append(f"at {width} px a table of ordinary words is laid out differently because of how a long word wraps: its words are broken to fit")
        if page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth"):
            found.append(f"at {width} px a wide table makes the page scroll sideways")
        page.close()
    return found


def scrolling_table_problems(browser):
    """A table wider than its room shows that it goes on: the edge it goes on
    past is shaded, and an edge at the table's own end is not."""
    found = []
    head = f"<!doctype html><html lang=en><head><meta name=viewport content='width=device-width, initial-scale=1'><style>{LOOK.read_text(encoding='utf-8')}</style></head>"
    wide = in_a_table(W)
    places = {"the page": wide, "a card": f"<section><h2>Column</h2><section><h3>Card</h3>{wide}</section></section>", "a dialog": f"<dialog open>{wide}</dialog>"}
    for scheme in ("light", "dark"):
        page = browser.new_page(viewport={"width": 375, "height": 800}, color_scheme=scheme, reduced_motion="reduce")

        def shaded():
            """Whether the left and the right edge differ from the middle, on
            the caption's line, where nothing else is drawn."""
            page.evaluate("document.querySelector('caption').style.visibility = 'hidden'")
            box = page.locator("[data-corvid-table]").bounding_box()
            at = lambda x: page.screenshot(clip={"x": round(x), "y": round(box["y"]) + 6, "width": 1, "height": 1})
            middle = at(box["x"] + box["width"] / 2)
            return at(box["x"] + 1) != middle, at(box["x"] + box["width"] - 2) != middle

        for name, shape in places.items():
            page.set_content(f"{head}<body><main>{shape}</main></body></html>")
            for where, scroll, expected in (("start", 0, (False, True)), ("middle", 200, (True, True)), ("end", 99999, (True, False))):
                page.evaluate("x => { document.querySelector('[data-corvid-table]').scrollLeft = x; }", scroll)
                if shaded() != expected:
                    found.append(f"{scheme}: a wide table in {name}, scrolled to its {where}, is shaded at (left, right) = {shaded()}, not {expected}")
        page.set_content(f"{head}<body><main>{in_a_table('Good')}</main></body></html>")
        if shaded() != (False, False):
            found.append(f"{scheme}: a table that fits is shaded at (left, right) = {shaded()}")
        page.close()
    return found


# A form of one field, drawn again after a refusal, as `form_for` writes
# it: the sentence follows the label and comes before the button.
REFUSED_FIELD = """<main><h1>Add link: one thing to fix</h1><form method="post"><label>Address<input name="address" value="example.com" aria-invalid="true" aria-describedby="said"></label><p id="said" class="corvid-refused">Write an address that begins with https://</p><button type="submit">Add link</button></form></main>"""


def refused_field_problems(browser):
    """A refused field of a one-field form keeps its room, with its
    sentence under it. The sentence was a part of the row, so on a phone it
    left the field 47 px wide and was drawn over it."""
    found = []
    for width in (375, 1280):
        page = browser.new_page(viewport={"width": width, "height": 800})
        page.set_content(f"<!doctype html><html lang=en><head><meta name=viewport content='width=device-width, initial-scale=1'><style>{LOOK.read_text(encoding='utf-8')}</style></head><body>{REFUSED_FIELD}</body></html>")
        field, said, button, form = (page.locator(what).bounding_box() for what in ("input", "#said", "button", "form"))
        if field["width"] < form["width"] / 2:
            found.append(f"at {width} px a refused field of a one-field form is {field['width']:.0f} px wide in a form of {form['width']:.0f} px")
        if said["y"] < field["y"] + field["height"]:
            found.append(f"at {width} px a refused field's sentence is drawn beside or over the field, not under it")
        if abs((button["y"] + button["height"]) - (field["y"] + field["height"])) > 1:
            found.append(f"at {width} px the button of a refused one-field form is not on the field's line")
        page.close()
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--channel", help="an installed browser to use, such as msedge")
    parser.add_argument("--cli", help="not used; taken so the browser workflow can run this like the other checks")
    args = parser.parse_args()
    found = []
    with sync_playwright() as p:
        browser = p.chromium.launch(channel=args.channel)
        for scheme in ("light", "dark"):
            found += problems(browser.new_page(color_scheme=scheme, reduced_motion="reduce"), scheme)
        found += long_word_problems(browser)
        found += refused_field_problems(browser)
        found += scrolling_table_problems(browser)
        browser.close()
    if found:
        raise SystemExit("\n".join(found))
    print("page look: text is readable, focus is shown and a link in a sentence is underlined, in light and dark; a long word widens no page; a wide table shows that it scrolls")


if __name__ == "__main__":
    main()
