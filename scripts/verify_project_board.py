"""Exercise drag, keyboard and confirmed assistant moves on a freshly scaffolded board."""
import argparse
from contextlib import closing
from http.cookies import SimpleCookie
import json
import os
from pathlib import Path
import secrets
import sqlite3
import subprocess
from tempfile import TemporaryDirectory
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright
from serve_test_session import seed_session, set_role
from verify_reading_list import serve


EXAMPLE = Path(__file__).resolve().parents[1] / "examples/project_board"


def request(url, headers, payload=None):
    body = json.dumps(payload).encode() if payload is not None else None
    req = Request(url, data=body, headers={**headers, "Content-Type": "application/json"})
    try:
        with urlopen(req, timeout=10) as reply:
            return reply.status, json.load(reply)
    except HTTPError as error:
        return error.code, json.load(error)


def trial(cli, browser, root, renamed):
    root.mkdir()
    subprocess.run([cli, "new", "board"], cwd=root, check=True)
    root = root / "board"
    assert (root / "src/main.cor").read_text() == (EXAMPLE / "src/main.cor").read_text()
    subprocess.run([cli, "check"], cwd=root, check=True)
    name = "move_card"
    permission = "board.edit"
    if renamed:
        source = root / "src/main.cor"
        alternate, alternate_permission = "schedule_review", "review.schedule"
        source.write_text(source.read_text().replace(name, alternate).replace(permission, alternate_permission),
                          encoding="utf-8")
        name, permission = alternate, alternate_permission
    secret = secrets.token_hex(32)
    env = dict(os.environ, CORVID_SERVE_DATA_DIR=str(root / "sessions"), CORVID_CSRF_SECRET=secret,
               CORVID_OAUTH_GOOGLE_CLIENT_ID="test", CORVID_OAUTH_GOOGLE_CLIENT_SECRET="test")
    database = root / "board.sqlite"

    def row():
        with closing(sqlite3.connect(database)) as db:
            title, column, position, revision = db.execute(
                'SELECT title, "column", position, revision FROM Card WHERE id=1').fetchone()
        return title, json.loads(column)["variant"], position, revision

    subprocess.run([cli, "migrate", "up", "--database", database], cwd=root, check=True)
    subprocess.run([cli, "run", "src/main.cor", "--target", "interp"], cwd=root, env=env, check=True)
    subprocess.run([cli, "contract", "ts-client", "src/main.cor", "--out", "generated"],
                   cwd=root, env=env, check=True)
    api = (root / "generated/api.ts").read_text()
    assert f"{name}(move: MoveCard)" in api and f'("{name}", move)' in api
    if renamed:
        assert "move_card" not in api
    with serve(cli, root, env) as url:
        auth = root / "sessions/auth.sqlite"
        editor = seed_session(auth, "editor-1", "project", secret)
        viewer = seed_session(auth, "viewer-2", "project", secret)
        set_role(auth, "editor-1", "editor", True)
        set_role(auth, "viewer-2", "viewer", True)
        with urlopen(Request(url, headers=viewer), timeout=10) as page:
            viewer_html = page.read().decode()
            assert "Plan the release" in viewer_html and "data-corvid-action" not in viewer_html
        path = "/actions/" + name

        def tools(headers):
            status, reply = request(url + "/mcp", headers, {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
            assert status == 200, reply
            return reply["result"]["tools"]

        offered = {tool["name"]: tool for tool in tools(editor)}
        assert set(offered) == {name, "list_cards"}
        discovered = offered[name]
        assert [tool["name"] for tool in tools(viewer)] == ["list_cards"]
        schema = discovered["inputSchema"]
        input_record = schema
        if "$ref" in schema:
            for key in schema["$ref"].removeprefix("#/").split("/"):
                input_record = input_record[key]
        assert set(input_record["required"]) == {"card", "to", "position", "revision"}
        status, contract = request(url + "/.well-known/corvid", {})
        assert status == 200
        action = next(a for a in contract["actions"] if a["name"] == name)
        assert action["name"] == name and permission in json.dumps(action), action
        assert path in request(url + "/openapi.json", {})[1]["paths"]

        missing = {"card": 999, "to": {"variant": "Done", "fields": []}, "position": 4, "revision": 1}
        status, result = request(url + path, editor, missing)
        assert status == 200 and result["tag"] == "err" and "Deleted" in json.dumps(result), result
        assert request(url + path, editor, dict(missing, card=1, position=501))[0] == 400

        def propose(revision):
            args = {"card": 1, "to": {"variant": "Done", "fields": []}, "position": 4, "revision": revision}
            call = {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": args}}
            status, reply = request(url + "/mcp", editor, call)
            pending = reply["result"]["structuredContent"]
            assert status == 200 and pending["status"] == "confirmation_required", reply
            return pending["confirm"]

        title, _, _, original_revision = row()
        status, observed = request(url + "/mcp", editor, {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "list_cards", "arguments": {}}})
        assert status == 200, observed
        content = observed["result"]["structuredContent"]
        assert content["status"] == "done" and content["result"][0]["revision"] == original_revision, observed
        pending = propose(content["result"][0]["revision"])
        assert row() == (title, "Planned", 0, original_revision)
        assert request(url + pending, viewer, {})[0] == 403

        def session(credentials):
            context = browser.new_context()
            for key, cookie in SimpleCookie(credentials["Cookie"]).items():
                context.add_cookies([{"url": url, "name": key, "value": cookie.value,
                                      "httpOnly": key == "corvid_session"}])
            return context

        with session(editor) as context, session(viewer) as observer:
            page = context.new_page()
            page.goto(url)
            remote = observer.new_page()
            remote.goto(url)
            card = page.get_by_role("region", name=title, exact=True)
            remote_card = remote.get_by_role("region", name=title, exact=True)
            outcome = page.get_by_role("status")
            expect(remote_card.get_by_role("button")).to_have_count(0)

            # Keep a real rendered revision while another tab saves a move.
            stale = context.new_page()
            stale.goto(url)
            stale.route(url + "/", lambda route: route.abort())
            stale_button = stale.get_by_role("region", name=title, exact=True).get_by_role(
                "button", name="Move to In progress")

            page.keyboard.press("Tab")
            expect(card.get_by_role("button", name="Move to In progress")).to_be_focused()
            with page.expect_response(lambda r: r.url == url + path) as answer:
                page.keyboard.press("Enter")
            assert answer.value.ok
            expect(outcome).to_contain_text("Move to In progress completed")
            expect(card.get_by_role("heading")).to_be_focused()
            expect(remote_card).to_contain_text("In progress, position 0")
            assert row() == (title, "InProgress", 0, original_revision + 1)

            with stale.expect_response(lambda r: r.url == url + path) as conflict:
                stale_button.press("Enter")
            assert conflict.value.ok and conflict.value.json()["tag"] == "err"
            expect(stale.get_by_role("status")).to_contain_text("Move refused")
            assert row()[3] == original_revision + 1
            stale.close()

            target = page.get_by_role("region", name="Done", exact=True)
            expect(target.get_by_role("heading", name="Done")).to_be_visible()
            page.evaluate("""document.addEventListener('dragover', () => {
                const highlighted = document.querySelector('[data-destination]');
                if (highlighted && getComputedStyle(highlighted).outlineStyle === 'solid')
                    window.highlightedColumn = highlighted.firstElementChild.textContent;
            })""")
            with page.expect_response(lambda r: r.url == url + path) as dragged:
                card.get_by_role("heading").drag_to(target.get_by_role("heading", name="Done"))
            assert page.evaluate("window.highlightedColumn") == "Done"
            assert dragged.value.ok
            expect(outcome).to_contain_text("Move to Done completed")
            expect(remote_card).to_contain_text("Done, position 0")
            assert row() == (title, "Done", 0, original_revision + 2)

            status, result = request(url + pending, editor, {})
            assert status == 200 and result["tag"] == "err" and "Changed" in json.dumps(result), result
            assert request(url + pending, editor, {})[0] == 404
            pending = propose(row()[3])
            status, result = request(url + pending, editor, {})
            assert status == 200 and result["tag"] == "ok", result
            saved = row()
            assert saved == (title, "Done", 4, original_revision + 3)
            expect(remote_card).to_contain_text("Done, position 4")
            expect(card).to_contain_text("Done, position 4")

            # Revoke edit while keeping view permission and the displayed form.
            page.route(url + "/", lambda route: route.abort())
            set_role(auth, "editor-1", "viewer", True)
            set_role(auth, "editor-1", "editor", False)
            with page.expect_response(lambda r: r.url == url + path) as denied:
                card.get_by_role("button", name="Move earlier").press("Enter")
            assert denied.value.status == 403
            expect(outcome).to_contain_text("Permission denied")
            assert row() == saved
            set_role(auth, "editor-1", "viewer", False)
            set_role(auth, "editor-1", "editor", True)
        revoked = propose(saved[3])
        set_role(auth, "editor-1", "editor", False)
        assert tools(editor) == []
        assert request(url + revoked, editor, {})[0] == 403
        assert row() == saved
    with serve(cli, root, env) as url:
        assert row() == saved
        assert request(url + path, viewer, {})[0] == 403
    print(f"{name}: keyboard, contract, scoped discovery, confirmation, stale revisions, revocation and restart passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", type=Path, help="legacy positional CLI path")
    parser.add_argument("--cli", type=Path)
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    cli = args.cli or args.binary
    if cli is None:
        parser.error("supply --cli PATH_TO_CORVID")
    with TemporaryDirectory() as tmp, sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=args.channel)
        for renamed in (False, True):
            trial(cli.resolve(), browser, Path(tmp) / ("renamed" if renamed else "board"), renamed)
        browser.close()
