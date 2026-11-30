"""Exercise the enhanced form against the same held/quick/failing model cases as serve_action_runs."""
import argparse
from contextlib import ExitStack, closing
from http.cookies import SimpleCookie
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
from threading import Event, Thread
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright

from check_fan_out_receipt import temporary_project
from serve_test_session import seed_session, set_role
from verify_reading_list import serve


def verify(cli, channel):
    release = Event()
    calls = []

    class Model(BaseHTTPRequestHandler):
        def do_POST(self):
            assert self.path == "/v1/chat/completions"
            messages = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            prompt = messages["messages"][-1]["content"]
            calls.append(prompt)
            if "held" in prompt and not release.wait(50):
                self.send_error(504)
                return
            if "fail" in prompt:
                self.send_error(400)
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(b'{"choices":[{"message":{"role":"assistant","content":"ok"}}]}')

    with ExitStack() as stack:
        root = stack.enter_context(temporary_project())
        (root / "src").mkdir()
        shutil.copyfile(Path(__file__).with_name("fan_out_progress.cor"), root / "src/main.cor")
        model = stack.enter_context(ThreadingHTTPServer(("127.0.0.1", 0), Model))
        Thread(target=model.serve_forever, daemon=True).start()
        stack.callback(model.shutdown)
        stack.callback(release.set)
        secret = secrets.token_hex(32)
        env = dict(os.environ, CORVID_SERVE_DATA_DIR=str(root / "state"), CORVID_CSRF_SECRET=secret,
                   CORVID_OAUTH_GOOGLE_CLIENT_ID="test", CORVID_OAUTH_GOOGLE_CLIENT_SECRET="test",
                   CORVID_MODEL=f"openai-compat:http://127.0.0.1:{model.server_port}/v1:local-model")
        env.pop("CORVID_TEST_MOCK_LLM", None)
        service = stack.enter_context(ExitStack())
        url = service.enter_context(serve(cli, root, env))
        with urlopen(url + "/.well-known/corvid", timeout=10) as response:
            actions = {action["name"]: action for action in json.load(response)["actions"]}
        capability = actions["summarize"]["progress"]
        assert "progress" not in actions["next_page"]
        auth = root / "state/auth.sqlite"
        headers = seed_session(auth, "ana", "public", secret)
        set_role(auth, "ana", "editor", True)
        browser = stack.enter_context(sync_playwright()).chromium.launch(channel=channel)
        stack.callback(browser.close)
        context = browser.new_context()
        context.add_cookies([{"url": url, "name": k, "value": v.value, "httpOnly": k == "corvid_session"}
                             for k, v in SimpleCookie(headers["Cookie"]).items()])
        page = context.new_page()
        posts = []
        page.on("request", lambda req: posts.append(req) if req.method == "POST" else None)
        page.goto(url)
        status = page.locator("[data-corvid-form-status]")
        output = page.locator("[data-corvid-form-result]")
        summarize = page.get_by_role("button", name="Summarize", exact=True)

        # End only the first HTTP stream after forwarding its real midway snapshot.
        # Edge owns the EventSource and must reconnect with the same run and cursor.
        def interrupt(route):
            request = Request(route.request.url, headers={"Cookie": headers["Cookie"], "Accept": "text/event-stream"})
            with urlopen(request, timeout=15) as stream:
                frame = []
                for line in stream:
                    frame.append(line)
                    if line.strip():
                        continue
                    data = next((json.loads(s[5:]) for s in frame if s.startswith(b"data:")), None)
                    if data and any(g["completed"] == 1 and g["running"] == 1 for g in data["groups"]):
                        route.fulfill(content_type="text/event-stream", body=b"".join(frame))
                        return
                    frame.clear()
            raise AssertionError("Stream ended before the held sibling was observed")

        page.route("**/runs/*/progress", interrupt, times=1)
        with page.expect_request(lambda r: r.url.endswith("/progress") and "last-event-id" in r.headers) as reconnect:
            with page.expect_response("**/actions/summarize") as admission:
                summarize.click()
            expect(status).to_contain_text("1 of 2 finished, 1 succeeded, 0 errored, 0 cancelled, 1 running")
            expect(summarize).to_be_disabled()
        receipt = admission.value.json()
        assert admission.value.status == 202 and receipt["kind"] == "action_run"
        assert admission.value.request.headers["prefer"] == capability["prefer"]
        progress = url + receipt["progress"]
        location = url + admission.value.headers["location"]
        assert receipt["progress"] == capability["stream"].format(run=receipt["run"])
        assert admission.value.headers["location"] == capability["status"].format(run=receipt["run"])
        assert reconnect.value.method == "GET" and reconnect.value.url == progress
        with page.expect_response(location) as final:
            release.set()
        result = final.value.json()["result"]
        assert result == {"status": 200, "body": "ok ok"}
        expect(status).to_contain_text("Action succeeded (HTTP 200).")
        expect(output).to_have_text('"ok ok"')
        assert len(posts) == 1 and len(calls) == 2

        with page.expect_response(lambda r: "/runs/" in r.url and not r.url.endswith("/progress")) as failure:
            page.get_by_role("button", name="Fail first item").click()
        failed = failure.value.json()
        assert failed["state"] == "failed" and len(calls) == 3
        result = failed["result"]
        expect(status).to_contain_text(f'Action failed (HTTP {result["status"]}).')
        expect(status).to_contain_text("3 of 3 finished, 0 succeeded, 1 errored, 2 cancelled, 0 running, 0 pending")
        assert json.loads(output.text_content()) == result["body"]

        with page.expect_response("**/actions/next_page") as sync:
            page.get_by_role("button", name="Next page").click()
        assert "prefer" not in sync.value.request.headers and sync.value.status == 200
        expect(output).to_have_text("2")

        release.clear()
        summarize.click()
        expect(status).to_contain_text("1 of 2 finished")
        with closing(sqlite3.connect(auth)) as db, db:
            db.execute("UPDATE auth_sessions SET expires_ms=1 WHERE actor_id='ana'")
        expect(status).to_have_text("Sign in to read this run.", timeout=15000)
        expect(summarize).to_be_enabled()
        expect(output).to_be_empty()
        release.set()

        # A restart discards transient runs. Follow the saved receipt through the
        # shipped reader and both real 404s, without waiting for retention expiry.
        service.close()
        stack.enter_context(serve(cli, root, env, port=urlsplit(url).port))
        message = page.evaluate("""async ([receipt, location]) => {
            const { showRunProgress } = await import('/target/wasm/action-progress.js');
            return showRunProgress({url: document.URL, headers: new Headers({Location: location})}, receipt,
                document.querySelector('[data-corvid-form-status]'), document.querySelector('[data-corvid-form-result]'));
        }""", [receipt, location])
        assert message == "Run unavailable or expired." and len(posts) == 4
        print("Verified live counts, GET reconnect, both terminal results, synchronous form, session loss and missing run.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    verify(args.cli.resolve(), args.channel)
