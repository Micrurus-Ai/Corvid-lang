"""Verify the checked Corvid stream binding and its served browser lifecycle."""
import argparse
from contextlib import contextmanager
import os
import json
from html.parser import HTMLParser
from urllib.request import urlopen
from pathlib import Path
import queue
import re
import shutil
import socket
import subprocess
import tempfile
import time
from uuid import uuid4

from controlled_stream_provider import controlled_provider

ROOT = Path(__file__).resolve().parents[1]
LABEL = 'main.cor: <unsafe>&"'

APP = '''
prompt answer(topic: String) -> Stream<String>:
    "{topic}"

agent records() -> Stream<Issue>:
    for text in answer("review"):
        if text != "":
            yield Issue("main.cor", text)

agent choices() -> Stream<ReviewEvent>:
    for text in answer("review"):
        if text != "":
            yield Finding(Issue("main.cor", text))
    yield Finished("Review complete")

fn finding_link(issue: Issue) -> ui.View:
    return ui.link(issue.file + ": " + issue.message, "#details")

server views:
    route GET "/records" -> json Stream<Issue>:
        return records()
    route GET "/choices" -> json Stream<ReviewEvent>:
        return choices()
    route GET "/" -> html:
        records_view = ui.stream("GET /records", finding_link)
        choices_view = ui.stream("GET /choices", review_row)
        return ui.page("Review", [records_view, choices_view])
'''


@contextmanager
def workspace():
    # Inherit the parent's ACL, including the builder sandbox's access.
    path = Path(tempfile.gettempdir()) / ("corvid-stream-views-" + uuid4().hex)
    path.mkdir()
    try:
        yield path
    finally:
        shutil.rmtree(path)


def source_example():
    proposal = (ROOT / "docs/proposals/typed-stream-views.md").read_text(encoding="utf-8")
    return proposal.split("```corvid\n", 1)[1].split("```", 1)[0] + APP


def check(cli, source, env):
    app = source_example()
    source.write_text(app, encoding="utf-8")
    subprocess.run([cli, "test", source], cwd=source.parent, env=env, check=True)
    contract = json.loads(subprocess.check_output([cli, "contract", "app", source, "--out", "-"],
                                                  cwd=source.parent, env=env))
    streams = {r["path"]: r["pagination"]["item_type"] for r in contract["routes"]
               if (r.get("pagination") or {}).get("style") == "stream"}
    assert streams["/records"] == "Issue" and streams["/choices"] == "ReviewEvent", streams
    for invalid, expected, site in [
        (app.replace('ui.stream("GET /records", finding_link)', 'ui.stream("GET /missing", finding_link)'),
         "no declared route", 'ui.stream("GET /missing"'),
        (app.replace('route GET "/records" -> json Stream<Issue>:\n        return records()',
                     'route GET "/records" -> json Stream<ReviewEvent>:\n        return choices()'),
         "renderer `finding_link`", 'ui.stream("GET /records", finding_link)'),
        ('import "std:env" as env\n' + app.replace('    return ui.link(issue.file',
           '    config = env.env_get("ROW_LABEL")\n    return ui.link(issue.file'),
         "server-only dependency", 'config = env.env_get'),
        (app.replace('fn finding_link(issue: Issue) -> ui.View:', 'fn finding_link(issue: Issue) -> String:')
            .replace('return ui.link(issue.file + ": " + issue.message, "#details")', 'return issue.message'),
         "renderer `finding_link`", 'ui.stream("GET /records", finding_link)'),
    ]:
        assert invalid != app
        source.write_text(invalid, encoding="utf-8")
        run = subprocess.run([cli, "check", source], cwd=source.parent, env=env,
                             capture_output=True, encoding="utf-8", errors="replace")
        diagnostic = run.stdout + run.stderr
        line = next(i for i, text in enumerate(invalid.splitlines(), 1) if site in text)
        assert run.returncode and "E0729" in diagnostic and expected in diagnostic, diagnostic
        assert f"review.cor:{line}:" in diagnostic, diagnostic
    source.write_text(app, encoding="utf-8")
    subprocess.run([cli, "check", source], cwd=source.parent, env=env, check=True)
    print("Record and choice accepted. Incompatible renderer and server-only dependency rejected.", flush=True)


@contextmanager
def served_app(cli, source, env):
    with controlled_provider() as (provider_port, calls):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        env = dict(env, CORVID_MODEL=f"openai-compat:http://127.0.0.1:{provider_port}/v1:local-model",
                   CORVID_TEST_MOCK_LLM="0", OPENAI_COMPAT_API_KEY="", NO_PROXY="127.0.0.1")
        service = subprocess.Popen([cli, "serve", source, "--listen", f"127.0.0.1:{port}"],
                                   cwd=source.parent, env=env)
        try:
            for attempt in range(100):
                if service.poll() is not None:
                    raise RuntimeError("corvid serve exited")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=.2):
                        break
                except OSError:
                    time.sleep(.1)
            yield f"http://127.0.0.1:{port}", calls
        finally:
            service.terminate()
            service.wait(timeout=10)


class Bindings(HTMLParser):
    def __init__(self):
        super().__init__()
        self.by_path = {}

    def handle_starttag(self, tag, attrs):
        if tag == "corvid-stream-view":
            binding = json.loads(dict(attrs)["data-binding"])
            self.by_path[binding["path"]] = binding


def read_event(response):
    event = {}
    while line := response.readline():
        line = line.decode().strip()
        if not line and event:
            return event["event"], json.loads(event["data"])
        if ":" in line:
            key, value = line.split(":", 1)
            event[key] = value.strip()
    raise AssertionError("stream ended without a terminal event")


def http_check(url, calls):
    bindings = Bindings()
    with urlopen(url, timeout=8) as page:
        bindings.feed(page.read().decode())
    assert bindings.by_path.keys() == {"/records", "/choices"}
    with urlopen(url + "/.well-known/corvid/stream.js", timeout=8) as response:
        runtime = response.read().decode()
    # Load the served row functions in Node. Edge exercises the registered elements.
    runner = "class HTMLElement {}\nconst customElements = {define() {}};\n" + runtime + """
const [binding, wire] = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
process.stdout.write(renderStreamRow(binding.program, streamItem(wire, binding.item, binding.types)));
"""
    for path, end in (("/records", "failed"), ("/choices", "completed"), ("/records", "empty"), ("/records", "cancel")):
        with urlopen(url + path, timeout=15) as response:
            commands, closed = calls.get(timeout=8)
            if end != "empty":
                commands.put('<unsafe>&"')
                event, wire = read_event(response)
                assert event == "chunk", (event, wire)
                rendered = subprocess.check_output(["node", "-e", runner], text=True,
                    input=json.dumps([bindings.by_path[path], wire]))
                assert "main.cor: &lt;unsafe&gt;&amp;&quot;" in rendered, rendered
                assert not closed.is_set(), "producer finished before first row"
            if end != "cancel":
                commands.put(None if end == "failed" else "DONE")
                if path == "/choices":
                    event, wire = read_event(response)
                    assert event == "chunk" and wire["variant"] == "Finished", (event, wire)
                event, data = read_event(response)
                assert event == ("completed" if end == "empty" else end), (event, data)
        assert closed.wait(8), "disconnect did not reach provider"
    print("Served records and choices rendered before completion. Empty, failure and disconnect passed.", flush=True)


def browser_check(url, calls, channel):
    from playwright.sync_api import expect, sync_playwright

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=channel)
        page = browser.new_page()
        page.goto(url)
        for end in ("complete", "choice", "empty", "failure", "cancel", "unmount"):
            choice = end == "choice"
            region = page.get_by_role("group", name="/choices" if choice else "/records", exact=True)
            status = region.get_by_role("status")
            output = region.locator("[data-output]")
            region.get_by_role("button", name=re.compile("^Start")).click()
            commands, closed = calls.get(timeout=8)
            if end == "unmount":
                # Deliver queued events from the explicitly cancelled read after restart.
                previous.evaluate("""s => {
                    s.dispatchEvent(new MessageEvent('chunk', {data: '{"file":"late","message":"old"}'}));
                    s.dispatchEvent(new Event('completed'));
                }""")
                expect(status).to_have_text("Loading")
            if end == "cancel":
                previous = region.locator("..").evaluate_handle("element => element.source")
            expect(output).to_be_empty()
            if end == "empty":
                commands.put("DONE")
                expect(status).to_have_text("Complete")
                expect(output).to_be_empty()
            else:
                commands.put('<unsafe>&"')
                row = output.get_by_text(LABEL, exact=True)
                expect(row).to_be_visible()
                expect(status).to_have_text("Streaming")
                assert not output.locator("unsafe").count()
                if not choice:
                    row.click()
                    expect(row).to_be_focused()
                    assert page.url.endswith("#details")
                if end in ("complete", "choice"):
                    commands.put("next")
                    commands.put("DONE")
                    expect(status).to_have_text("Complete")
                    expect(output.get_by_text("main.cor: next")).to_be_visible()
                    if choice:
                        expect(output.get_by_text("Review complete")).to_be_visible()
                    else:
                        expect(row).to_be_focused()
                elif end == "failure":
                    commands.put(None)
                    expect(status).to_contain_text("Stream failed")
                    expect(row).to_be_focused()
                elif end == "cancel":
                    region.get_by_role("button", name="Cancel").click()
                    expect(status).to_have_text("Cancelled")
                else:
                    widget = region.locator("..").element_handle()
                    widget.evaluate("el => el.remove()")
                    assert closed.wait(8), "unmount left the provider connected"
                    widget.evaluate("el => document.querySelector('main').append(el)")
                    expect(status).to_have_text("Interrupted")
                expect(row).to_be_visible()
            assert closed.wait(8), "provider connection stayed open"
        try:
            calls.get(timeout=1)
        except queue.Empty:
            pass
        else:
            raise AssertionError("provider received an unsolicited invocation")
        browser.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--channel", help="also run browser acceptance, e.g. msedge")
    args = parser.parse_args()
    with workspace() as directory:
        source = directory / "review.cor"
        env = dict(os.environ, CORVID_HOME=str(ROOT))
        check(args.cli.resolve(), source, env)
        with served_app(args.cli.resolve(), source, env) as (url, calls):
            http_check(url, calls)
            if args.channel:
                browser_check(url, calls, args.channel)
