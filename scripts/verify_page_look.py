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
  page's live region while that is empty.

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
        browser.close()
    if found:
        raise SystemExit("\n".join(found))
    print("page look: text is readable, focus is shown and a link in a sentence is underlined, in light and dark")


if __name__ == "__main__":
    main()
