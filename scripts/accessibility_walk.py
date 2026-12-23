"""Walk the pages a Corvid app serves and report what a person using a
keyboard or a screen reader would meet.

Each page is opened in Chromium in a light and in a dark colour scheme,
checked with axe-core, and walked with Tab to find any control that takes
focus without showing it. Focus is followed into a component's open shadow
root, so a component is judged by the control inside it that has focus.

    # One app that is already running:
    python scripts/accessibility_walk.py --url http://127.0.0.1:8080

    # Every example under examples/ that serves pages, each served in turn:
    python scripts/accessibility_walk.py --every-example --cli target/debug/corvid

Needs `pip install playwright axe-playwright-python` and
`playwright install chromium`. Writes one JSON file of findings and prints
the findings grouped by rule. Exits 1 when anything was found.

Which pages it visits: `/`, every GET route `corvid serve` lists when it
starts (with `--every-example`), and every link on those pages to the same
app. When the app has `--dev-sign-in`, the walk first checks the sign-in
page and then signs in with every role, so pages behind sign-in are
reached.

What it does not cover:
- Pages behind a route with a parameter (`/tickets/{id}`): the walk does
  not know which values exist. Only those a page links to are visited.
- Pages reached only after a form is posted, such as a refused form or a
  confirmation. A refused form is checked in a browser by
  `scripts/verify_refused_form_in_a_browser.py`.
- Whether a change made without a reload is announced: axe reads the page
  as it stands.
- Built servers (`corvid build --target server`): it serves with
  `corvid serve`.
- An example that does not start on its own (one that needs a package set
  up by another script, or a provider's key) is reported as not started.
"""
import argparse
import collections
import json
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from urllib.parse import urljoin, urlparse

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
MOST_PAGES = 40
SKIPPED_ROUTES = ("/.well-known", "/openapi", "/auth/", "/__", "{")


# The control that holds focus, and whether focus is drawn on it.
#
# A component that keeps its controls in an open shadow root (the booking
# example's `<calendar-date>`) is what `document.activeElement` names when
# a day inside it has focus. So focus is followed down through each open
# shadow root to the element that really holds it, and focus counts as
# drawn when that element shows an outline or a shadow, or when the
# component around it does (its own `:focus-within` style). For an element
# with no shadow root the two are the same element, judged as before. A
# closed shadow root cannot be looked into, so its host is judged alone.
FOCUSED_CONTROL = """() => {
    const host = document.activeElement;
    if (!host || host === document.body) return null;
    let el = host;
    while (el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    const shows = (node) => {
        const s = getComputedStyle(node);
        return (s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0) || s.boxShadow !== 'none';
    };
    const drawn = shows(el) || (el !== host && shows(host));
    const text = (el.innerText || el.value || el.name || host.innerText || '').slice(0, 40);
    return {tag: host.tagName.toLowerCase(), text, drawn};
}"""


def focus_not_drawn(page):
    """Tab through the page; each control that takes focus without showing it."""
    unseen = []
    for _ in range(40):
        page.keyboard.press("Tab")
        found = page.evaluate(FOCUSED_CONTROL)
        if found is None:
            break
        if not found["drawn"]:
            unseen.append({"tag": found["tag"], "text": found["text"]})
    return unseen


def check(page, axe, app, scheme, url, status):
    violations = [
        {"id": v["id"], "impact": v["impact"], "help": v["help"], "nodes": [n["target"] for n in v["nodes"]][:5]}
        for v in axe.run(page).response["violations"]
    ]
    return {"app": app, "scheme": scheme, "url": url, "status": status, "violations": violations, "focus_not_drawn": focus_not_drawn(page)}


def sign_in_with_every_role(page, axe, app, scheme, base, results):
    """Check the development sign-in page, then sign in with every role on it."""
    address = urljoin(base, "/auth/dev")
    answer = page.goto(address, wait_until="networkidle")
    if not answer or answer.status != 200 or not page.query_selector("form"):
        return
    results.append(check(page, axe, app, scheme, address, 200))
    page.goto(address, wait_until="networkidle")
    for box in page.query_selector_all("input[type=checkbox]"):
        box.check()
    name = page.query_selector("input[type=text], input:not([type])")
    if name:
        name.fill("walker")
    page.click("form [type=submit], form button")
    page.wait_for_load_state("networkidle")


def walk(base, app, routes, browser, axe):
    host = urlparse(base).netloc
    results = []
    for scheme in ("light", "dark"):
        context = browser.new_context(color_scheme=scheme)
        page = context.new_page()
        sign_in_with_every_role(page, axe, app, scheme, base, results)
        queue = [urljoin(base, route) for route in ["/", *routes]]
        seen = {urljoin(base, "/auth/dev")}
        while queue and len(seen) < MOST_PAGES:
            url = queue.pop(0)
            if url in seen:
                continue
            seen.add(url)
            try:
                answer = page.goto(url, wait_until="networkidle", timeout=15000)
            except Exception as error:  # noqa: BLE001 - reported, not hidden
                results.append({"app": app, "scheme": scheme, "url": url, "error": str(error)[:200]})
                continue
            if not answer or "html" not in answer.headers.get("content-type", ""):
                continue
            results.append(check(page, axe, app, scheme, url, answer.status))
            for href in page.eval_on_selector_all("a[href]", "links => links.map(link => link.href)"):
                href = href.split("#")[0]
                parsed = urlparse(href)
                if parsed.netloc == host and not parsed.path.startswith("/auth/") and href not in seen:
                    queue.append(href)
        context.close()
    return results


def served(cli, project, port):
    """Serve `project` with `corvid serve` on `port`; the process and the routes it lists, or None."""
    sources = list((project / "src").glob("*.cor"))
    flags = []
    if any(line.startswith("identity") for source in sources for line in source.read_text(encoding="utf-8").splitlines()):
        flags.append("--dev-sign-in")
    if any("connector" in source.read_text(encoding="utf-8") for source in sources):
        flags += ["--mode", "mock"]
    log = project / "serve.log"
    process = subprocess.Popen([cli, "serve", "src/main.cor", "--port", str(port), *flags], cwd=project,
                               stdout=log.open("w"), stderr=subprocess.STDOUT)
    for _ in range(90):
        if process.poll() is not None:
            return None, log.read_text(encoding="utf-8")
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{port}/.well-known/corvid", timeout=2)
            listed = log.read_text(encoding="utf-8").splitlines()
            routes = [line.split()[1] for line in listed if line.startswith("  GET ")]
            return process, [route for route in routes if not any(skip in route for skip in SKIPPED_ROUTES)]
        except OSError:
            time.sleep(1)
    process.kill()
    return None, log.read_text(encoding="utf-8")


def every_example(cli, browser, axe):
    results, not_started = [], []
    port = 18400
    for example in sorted(path for path in (ROOT / "examples").iterdir() if (path / "src/main.cor").is_file()):
        text = "".join(source.read_text(encoding="utf-8") for source in (example / "src").glob("*.cor"))
        # Only an example that serves pages: it has a server or an action,
        # and draws a page.
        serves = "\nserver " in text or text.startswith("server ") or "\naction " in text
        if not serves or ("std:ui" not in text and "-> html" not in text):
            continue
        port += 1
        with tempfile.TemporaryDirectory() as work:
            project = Path(work) / example.name
            shutil.copytree(example, project)
            for args in (["migrate", "plan", "src/main.cor"], ["migrate", "up", "--program", "src/main.cor"]):
                subprocess.run([cli, *args], cwd=project, capture_output=True)
            process, routes = served(cli, project, port)
            if process is None:
                last = [line for line in routes.splitlines() if line.strip()][-1:] or ["no output"]
                not_started.append((example.name, last[0][:200]))
                continue
            try:
                results += walk(f"http://127.0.0.1:{port}", example.name, routes, browser, axe)
            finally:
                process.kill()
                process.wait()
    return results, not_started


def report(results, not_started):
    rules = collections.defaultdict(lambda: {"apps": set(), "help": "", "impact": "", "where": []})
    focus = collections.defaultdict(set)
    for result in results:
        if "error" in result:
            print(f"could not open {result['url']} ({result['app']}): {result['error']}")
            continue
        for violation in result["violations"]:
            rule = rules[violation["id"]]
            rule["apps"].add(result["app"])
            rule["help"], rule["impact"] = violation["help"], violation["impact"]
            if len(rule["where"]) < 3:
                rule["where"].append(f"{result['url']} ({result['scheme']}): {violation['nodes'][:2]}")
        for control in result["focus_not_drawn"]:
            focus[(control["tag"], control["text"])].add(result["app"])
    pages = len({(r["app"], r["url"]) for r in results})
    print(f"{pages} pages walked, each in light and dark")
    for name, rule in sorted(rules.items(), key=lambda item: -len(item[1]["apps"])):
        print(f"\n{name} ({rule['impact']}): {rule['help']}\n  in: {', '.join(sorted(rule['apps']))}")
        for where in rule["where"]:
            print(f"  e.g. {where}")
    for (tag, text), apps in focus.items():
        print(f"\nfocus not shown on <{tag}> {text!r} in: {', '.join(sorted(apps))}")
    for name, why in not_started:
        print(f"\nnot started: {name}: {why}")
    return bool(rules or focus)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--url", help="walk the app already running at this address")
    parser.add_argument("--every-example", action="store_true", help="serve and walk every example that has pages")
    parser.add_argument("--cli", default=str(ROOT / "target/debug/corvid"), help="the corvid binary, for --every-example")
    parser.add_argument("--out", default="accessibility-walk.json", help="where to write every finding as JSON")
    args = parser.parse_args()
    if bool(args.url) == args.every_example:
        parser.error("give either --url or --every-example")
    # Imported here so the focus check's test needs only Playwright.
    from axe_playwright_python.sync_playwright import Axe

    axe = Axe()
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        if args.url:
            results, not_started = walk(args.url, urlparse(args.url).netloc, [], browser, axe), []
        else:
            results, not_started = every_example(args.cli, browser, axe)
        browser.close()
    Path(args.out).write_text(json.dumps(results, indent=1), encoding="utf-8")
    sys.exit(1 if report(results, not_started) else 0)


if __name__ == "__main__":
    main()
