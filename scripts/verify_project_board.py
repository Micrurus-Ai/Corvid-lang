"""Exercise drag, keyboard and confirmed assistant moves on a freshly scaffolded board."""
import argparse
from contextlib import closing, contextmanager
from http.cookies import SimpleCookie
import json
import os
import re
from pathlib import Path
import secrets
import sqlite3
import subprocess
import time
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


@contextmanager
def explained(url, credentials):
    """Say what the page, its reads and the server each held when a step fails."""
    seen = {"events": []}
    try:
        yield seen
    except Exception:
        page, events = seen.get("page"), seen["events"]
        if page:
            print("Failed at:", round(time.monotonic() - seen["opened"], 2))
            markup = page.evaluate("document.querySelector('[data-corvid-activity]')?.outerHTML ?? 'no activity panel'")
            print("Panel markup:", markup[:4000])
            print("Page events:", *events[-120:], sep="\n  ")
            print("Server history:", json.dumps(request(url + "/__activity?limit=5", credentials)[1])[:3000], flush=True)
        raise


def watch(page, seen, whose):
    """Keep what a page logs, where it goes, and how each of its own reads ended."""
    seen.setdefault("opened", time.monotonic())
    seen.setdefault("page", page)

    def note(text):
        seen["events"].append(f"{time.monotonic() - seen['opened']:.2f} {whose}: {text}")

    def of_read(asked, how):
        if asked.resource_type == "fetch":
            note(f"{asked.method} {asked.url} {how}")

    page.on("console", lambda message: note(f"console {message.type}: {message.text}"))
    page.on("pageerror", lambda error: note(f"page error: {error}"))
    page.on("framenavigated", lambda frame: note(f"navigated: {frame.url}") if frame == page.main_frame else None)
    page.on("request", lambda asked: of_read(asked, "asked"))
    page.on("response", lambda reply: of_read(reply.request, f"answered {reply.status}"))
    page.on("requestfinished", lambda asked: of_read(asked, "read whole"))
    page.on("requestfailed", lambda asked: of_read(asked, f"failed: {asked.failure}"))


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
    # The call passes the action's returned-error status when it returns a Result.
    assert f"{name}(move: MoveCard)" in api and (f'("{name}", move)' in api or f'("{name}", move, ' in api)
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
            # A viewer may select a card and may not move one.
            assert "Plan the release" in viewer_html and "Select" in viewer_html, viewer_html
            assert "Move to" not in viewer_html and "Move earlier" not in viewer_html, viewer_html
        path = "/actions/" + name

        def tools(headers):
            status, reply = request(url + "/mcp", headers, {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
            assert status == 200, reply
            return reply["result"]["tools"]

        offered = {tool["name"]: tool for tool in tools(editor)}
        assert set(offered) == {name, "list_cards", "add_card", "read_board"}
        discovered = offered[name]
        assert sorted(tool["name"] for tool in tools(viewer)) == ["list_cards", "read_board"]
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
        # An action that returns its error answers 409 for a conflict.
        assert status == 409 and result["tag"] == "err" and "Deleted" in json.dumps(result), result
        assert request(url + path, editor, dict(missing, card=1, position=501))[0] == 400

        def propose(revision, to="Done", position=4, reason=None):
            args = {"card": 1, "to": {"variant": to, "fields": []}, "position": position, "revision": revision}
            call = {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": args}}
            if reason is not None:
                call["params"]["_meta"] = {"reason": reason}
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

        with session(editor) as context, session(viewer) as observer, explained(url, editor) as seen:
            page = context.new_page()
            watch(page, seen, "editor")
            page.goto(url)
            remote = observer.new_page()
            watch(remote, seen, "viewer")
            remote.goto(url)
            card = page.get_by_role("region", name=title, exact=True)
            remote_card = remote.get_by_role("region", name=title, exact=True)
            outcome = page.locator("#move-outcome")
            # A viewer's card has one button, to select it, and none that move it.
            expect(remote_card.get_by_role("button")).to_have_count(1)
            expect(remote_card.get_by_role("button", name="Select", exact=True)).to_have_count(1)

            # Keep a real rendered revision while another tab saves a move.
            stale = context.new_page()
            stale.goto(url)
            stale.route(url + "/", lambda route: route.abort())
            stale_button = stale.get_by_role("region", name=title, exact=True).get_by_role(
                "button", name="Move to In progress")

            # The side panel comes before the cards, on the page and for the
            # keyboard. Within a card, the keyboard reaches its controls in
            # the order they are written: select it, then move it.
            page.keyboard.press("Tab")
            expect(page.get_by_role("complementary").get_by_label("Message")).to_be_focused()
            card.get_by_role("button", name="Select", exact=True).focus()
            page.keyboard.press("Tab")
            expect(card.get_by_role("button", name="Move to In progress")).to_be_focused()
            with page.expect_response(lambda r: r.url == url + path) as answer:
                page.keyboard.press("Enter")
            assert answer.value.ok
            expect(outcome).to_have_text(title + ": Move to In progress. Done.")
            expect(card.get_by_role("heading")).to_be_focused()
            expect(remote_card).to_contain_text("In progress, position 0")
            assert row() == (title, "InProgress", 0, original_revision + 1)

            with stale.expect_response(lambda r: r.url == url + path) as conflict:
                stale_button.press("Enter")
            assert conflict.value.status == 409 and conflict.value.json()["tag"] == "err"
            # The page says why, from the action's error.
            expect(stale.locator("#move-outcome")).to_contain_text("Move refused: Changed")
            assert row()[3] == original_revision + 1
            stale.close()

            # A case of the action's error may name its own status
            # (`@status(404)`, `@status(503)`): the board reads the answer's
            # body, never the status alone, so it still says why.
            # Each case on a page of its own: the board drops a press made
            # while its last refresh is still running.
            for code, case in ((404, "NotOnTheBoard"), (503, "BoardOffline")):
                returned = {"tag": "err", "err": {"tag": "variant", "type": "MoveError", "variant": case, "fields": []}}
                faking = context.new_page()
                faking.route(url + path, lambda route, _request=None, body=json.dumps(returned), status=code: route.fulfill(
                    status=status, content_type="application/json", body=body))
                faking.goto(url)
                move = faking.get_by_role("region", name=title, exact=True).get_by_role("button", name="Move to Done")
                with faking.expect_response(lambda r: r.url == url + path) as faked:
                    move.press("Enter")
                assert faked.value.status == code
                expect(faking.locator("#move-outcome")).to_have_text("Move refused: " + case + ".")
                faking.close()
            assert row()[3] == original_revision + 1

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
            expect(outcome).to_have_text(title + ": Move to Done. Done.")
            expect(remote_card).to_contain_text("Done, position 0")
            assert row() == (title, "Done", 0, original_revision + 2)

            status, result = request(url + pending, editor, {})
            # The card changed since the assistant proposed the move: the
            # action ran and returned its conflict, which answers 409.
            assert status == 409 and result["tag"] == "err" and "Changed" in json.dumps(result), result
            assert request(url + pending, editor, {})[0] == 404
            pending = propose(row()[3])
            status, result = request(url + pending, editor, {})
            assert status == 200 and result["tag"] == "ok", result
            saved = row()
            assert saved == (title, "Done", 4, original_revision + 3)
            expect(remote_card).to_contain_text("Done, position 4")
            expect(card).to_contain_text("Done, position 4")

            # Visible agent activity (AA-3): the person's own history on the board.
            label = name.replace("_", " ").capitalize()
            activity = page.get_by_role("region", name="Activity", exact=True)
            said = activity.get_by_role("status")
            entries = activity.get_by_role("article")
            waiting = entries.filter(has_text="Waiting for you")
            expect(entries.first).to_contain_text("An assistant: " + label)
            expect(entries.first).to_contain_text("You confirmed it")
            expect(entries.filter(has_text="Not done: Changed").first).to_be_visible()
            expect(remote.get_by_role("region", name="Activity", exact=True).get_by_role("article")).to_have_count(0)

            # Declining runs nothing, and the request is spent.
            declined = propose(row()[3], "Planned", 0, "<b>Not started</b> yet, so it goes back")
            expect(waiting).to_have_count(1)
            # An entry says what was asked with each name told from its value.
            expect(waiting).to_contain_text("Card: 1, position: 0, to: Planned")
            # The assistant's reason is its own words, labelled, quoted and
            # set as text: its markup is shown, never drawn.
            expect(waiting.locator("dt", has_text="The assistant said")).to_have_count(1)
            expect(waiting.locator("dd", has_text="“<b>Not started</b> yet, so it goes back”")).to_have_count(1)
            expect(waiting.locator("b")).to_have_count(0)
            # A call that ran says what it spent; the board calls no model.
            expect(entries.filter(has_text="You confirmed it").first).to_contain_text("No cost")
            waiting.get_by_role("button", name="Decline").click()
            expect(said).to_have_text(label + " declined.")
            expect(entries.first).to_contain_text("You declined it")
            expect(entries.first).to_contain_text("Not run: the request was declined")
            expect(waiting).to_have_count(0)
            assert row() == saved
            assert request(url + declined, editor, {})[0] == 404

            # A confirmed call whose action returns a case answered under the
            # case's own status, a 404 or a 503, says the action's error, not
            # "already decided" or "Confirm failed".
            for code, case in ((404, "NotOnTheBoard"), (503, "BoardOffline")):
                held = propose(row()[3], "InProgress", 2)
                expect(waiting).to_have_count(1)
                returned = {"tag": "err", "err": {"tag": "variant", "type": "MoveError", "variant": case, "fields": []}}
                page.route(url + held, lambda route, _request=None, body=json.dumps(returned), status=code: route.fulfill(
                    status=status, content_type="application/json", body=body))
                waiting.get_by_role("button", name="Confirm").click()
                words = " ".join(part.lower() for part in re.findall("[A-Z][a-z]*", case)).capitalize()
                expect(said).to_have_text(label + " confirmed, but it was not done: " + words + ".")
                page.unroute(url + held)
                assert request(url + held.replace("/confirm", "/decline"), editor, {})[0] < 300
                expect(waiting).to_have_count(0)
            assert row() == saved

            # Confirming runs the action, and the board follows.
            propose(row()[3], "InProgress", 2)
            expect(waiting).to_have_count(1)
            waiting.get_by_role("button", name="Confirm").click()
            expect(said).to_have_text(label + " confirmed and done.")
            expect(card).to_contain_text("In progress, position 2")
            expect(remote_card).to_contain_text("In progress, position 2")
            confirmed = row()
            assert confirmed == (title, "InProgress", 2, saved[3] + 1), confirmed

            # A newer edit before the undo is kept, never overwritten.
            newer_move = {"card": 1, "to": {"variant": "Planned", "fields": []}, "position": 0, "revision": confirmed[3]}
            status, moved = request(url + path, editor, newer_move)
            assert status == 200 and moved["tag"] == "ok", moved
            newer = row()
            expect(entries.first).to_contain_text("You: " + label)
            change = entries.filter(has_text="position: 2, to: In progress").filter(has_text="You confirmed it")
            expect(change).to_have_count(1)
            change.get_by_role("button", name="Undo").click()
            expect(said).to_have_text("Undo refused: the change was edited since. The newer edit was kept.")
            expect(change).to_contain_text("Undo refused: a newer edit was kept")
            expect(change.get_by_role("button", name="Undo")).to_have_count(0)
            assert row() == newer

            # Undoing the newest change restores the card.
            expect(entries.first).to_contain_text("position: 0, to: Planned")
            entries.first.get_by_role("button", name="Undo").click()
            expect(said).to_have_text(label + " undone.")
            expect(card).to_contain_text("In progress, position 2")
            restored = row()
            assert restored[:3] == (title, "InProgress", 2) and restored[3] > newer[3], restored

            # A reload shows the same history the server keeps.
            page.reload()
            expect(entries.first).to_contain_text("Undone")
            expect(change).to_contain_text("Undo refused: a newer edit was kept")
            # One declined by hand, and the two whose faked confirm failed.
            expect(entries.filter(has_text="You declined it")).to_have_count(3)
            status, history = request(url + "/__activity", editor)
            assert status == 200, history
            listed = history["activity"]
            assert listed[0]["requested_by"] == {"kind": "person"} and listed[0]["undo"]["status"] == "undone", listed[0]
            assert listed[1]["confirmation"]["status"] == "confirmed" and listed[1]["undo"]["status"] == "conflict", listed[1]
            assert listed[2]["confirmation"]["status"] == "declined" and listed[2]["execution"]["status"] == "refused", listed[2]
            saved = restored
            lost = propose(saved[3], "Done", 0)
            expect(waiting).to_have_count(1)

            # Revoke edit while keeping view permission and the displayed form.
            page.route(url + "/", lambda route: route.abort())
            set_role(auth, "editor-1", "viewer", True)
            set_role(auth, "editor-1", "editor", False)
            with page.expect_response(lambda r: r.url == url + path) as denied:
                card.get_by_role("button", name="Move earlier").press("Enter")
            assert denied.value.status == 403
            expect(outcome).to_contain_text("Permission denied")
            assert row() == saved

            # A confirmation after the permission is gone runs nothing and is spent.
            waiting.get_by_role("button", name="Confirm").click()
            expect(said).to_have_text("Permission denied.")
            expect(entries.first).to_contain_text("Not run: the person may no longer call it")
            expect(waiting).to_have_count(0)
            assert row() == saved
            assert request(url + lost, editor, {})[0] == 404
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
