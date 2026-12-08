"""Verify the review desk through the served page and a delegated MCP client."""
import argparse
from contextlib import closing, ExitStack
from http.cookies import SimpleCookie
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
from tempfile import TemporaryDirectory
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from serve_test_session import seed_session, set_role
from verify_reading_list import serve


EXAMPLE = Path(__file__).resolve().parents[1] / "examples/review_desk"


def request(url, headers, payload=None, method=None):
    data = None if payload is None else json.dumps(payload).encode()
    req = Request(url, data, {**headers, "Content-Type": "application/json"}, method=method)
    try:
        with urlopen(req, timeout=10) as response:
            return response.status, response.read().decode()
    except HTTPError as error:
        return error.code, error.read().decode()


def trial(cli, root, browser=None):
    root.mkdir()
    for folder in ("src", "migrations"):
        shutil.copytree(EXAMPLE / folder, root / folder)
    subprocess.run([cli, "check", "src/main.cor"], cwd=root, check=True)
    subprocess.run([cli, "migrate", "up", "--database", "reviews.sqlite"], cwd=root, check=True)
    document = "Coastal survey"
    note = "Ask Mara about the appendix."
    with closing(sqlite3.connect(root / "reviews.sqlite")) as db, db:
        db.executemany("INSERT INTO Desk(owner, document, reviewed, personal_note, revision) "
                       "VALUES (?, ?, 0, ?, 1)", [
                           ("reviewer-1", document, note),
                           ("reviewer-2", "Another person's draft", "Other private note"),
                       ])
    secret = secrets.token_hex(32)
    env = dict(os.environ, CORVID_SERVE_DATA_DIR=str(root / "sessions"), CORVID_CSRF_SECRET=secret,
               CORVID_OAUTH_GOOGLE_CLIENT_ID="test", CORVID_OAUTH_GOOGLE_CLIENT_SECRET="test")
    with serve(cli, root, env) as url:
        auth = root / "sessions/auth.sqlite"
        person = seed_session(auth, "reviewer-1", "reviews", secret)
        set_role(auth, "reviewer-1", "reviewer", True)
        status, page = request(url + "/desk", person)
        assert status == 200 and document in page and note in page and "Finish review" in page
        assert "Another person's draft" not in page
        action = "read_review_desk"
        status, body = request(url + "/__delegations", person, {
            "label": "Desk assistant", "actions": [{"action": action, "mode": "allow"}],
            "expires_in_secs": 600,
        })
        assert status == 201, status
        grant = json.loads(body)
        assistant = {"Authorization": "Bearer " + grant["token"]}

        def rpc(method, **params):
            return request(url + "/mcp", assistant, {
                "jsonrpc": "2.0", "id": 1, "method": method, "params": params,
            })

        status, body = rpc("tools/list")
        assert status == 200
        assert [tool["name"] for tool in json.loads(body)["result"]["tools"]] == [action]

        def check_state(reviewed):
            status, body = rpc("tools/call", name=action, arguments={})
            assert status == 200 and note not in body and "personal_note" not in body
            result = json.loads(body)["result"]
            state = {"document": document, "reviewed": reviewed}
            assert result["structuredContent"] == {"status": "done", "result": state}, result
            assert json.loads(result["content"][0]["text"]) == state

        check_state(False)
        # The grant names one action. `finish_review` has no `assistants:`
        # line, so the assistant is refused it by name, direct call or not,
        # and the desk is unchanged.
        status, body = rpc("tools/call", name="finish_review", arguments={"revision": 1})
        assert status == 200 and json.loads(body)["error"]["message"] == "Unknown tool: finish_review", body
        check_state(False)
        # The grant is the person's authority, not a copy of it: with the
        # reviewer role removed the assistant reads nothing, and with it
        # restored the same grant reads again.
        set_role(auth, "reviewer-1", "reviewer", False)
        status, body = rpc("tools/call", name=action, arguments={})
        assert status == 200 and "error" in json.loads(body), body
        assert document not in body and note not in body
        status, body = rpc("tools/list")
        assert status == 200 and json.loads(body)["result"]["tools"] == [], body
        set_role(auth, "reviewer-1", "reviewer", True)
        check_state(False)
        if browser:
            with browser.new_context() as context:
                for key, cookie in SimpleCookie(person["Cookie"]).items():
                    context.add_cookies([{"url": url, "name": key, "value": cookie.value,
                                          "httpOnly": key == "corvid_session"}])
                page = context.new_page()
                page.goto(url + "/desk")
                with page.expect_response(lambda response: response.url == url + "/actions/finish_review") as reply:
                    page.get_by_role("button", name="Finish review").click()
                assert reply.value.ok or reply.value.status == 303
                page.goto(url + "/desk")
                page.get_by_text("Reviewed", exact=True).wait_for()
        else:
            status, body = request(url + "/actions/finish_review", person, {"revision": 1})
            assert status == 200 and json.loads(body)["tag"] == "ok", body
        check_state(True)
        status, page = request(url + "/desk", person)
        assert status == 200 and "Reviewed" in page and "Finish review" not in page
        status, _ = request(url + "/__delegations/" + grant["id"], person, method="DELETE")
        assert status == 204
        status, body = rpc("tools/call", name=action, arguments={})
        assert status == 401 and document not in body and note not in body
        assert request(url + "/desk", person)[0] == 200
    print("Verified the custom desk, private-field omission, an unoffered action refused, "
          "a removed role ending the read, fresh state and revoked grant.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--channel", default="msedge")
    parser.add_argument("--http-only", action="store_true")
    parser.add_argument("--project-dir", type=Path, help="create the disposable project at this unused path")
    args = parser.parse_args()
    with ExitStack() as stack:
        root = args.project_dir.resolve() if args.project_dir else Path(stack.enter_context(TemporaryDirectory())) / "desk"
        if args.http_only:
            trial(args.cli.resolve(), root)
        else:
            from playwright.sync_api import sync_playwright
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(channel=args.channel)
                try:
                    trial(args.cli.resolve(), root, browser)
                finally:
                    browser.close()
