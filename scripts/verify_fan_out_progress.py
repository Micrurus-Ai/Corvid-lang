"""Exercise the enhanced form against the same held/quick/failing model cases as serve_action_runs."""
import argparse
from contextlib import ExitStack, closing
from http.cookies import SimpleCookie
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
from queue import Queue
import secrets
import shutil
import sqlite3
from threading import Event, Thread
from urllib.parse import urlsplit
from urllib.request import urlopen

from playwright.sync_api import expect, sync_playwright

from check_fan_out_receipt import temporary_project
from serve_test_session import seed_session, set_role
from verify_browser_cache import origin
from verify_reading_list import serve


def verify(cli, channel):
    release = Event()
    calls = []
    progress_reads = Queue()
    interrupted_cursor = None

    def forward_progress(handler, stream):
        # End the first HTTP response after its real midway event. Read the
        # reconnect cursor at the origin, where Edge sends it on the next GET.
        nonlocal interrupted_cursor
        progress_reads.put((handler.command, handler.path, handler.headers.get("Last-Event-ID")))
        handler.send_response(stream.status)
        handler.send_header("Content-Type", "text/event-stream")
        handler.send_header("Cache-Control", "no-store")
        handler.send_header("Connection", "close")
        handler.end_headers()
        frame = []
        for line in stream:
            handler.wfile.write(line)
            if interrupted_cursor is not None:
                continue
            frame.append(line)
            if line.strip():
                continue
            data = next((json.loads(s[5:]) for s in frame if s.startswith(b"data:")), None)
            if data and any(g["completed"] == 1 and g["running"] == 1 for g in data["groups"]):
                interrupted_cursor = next(s[3:].strip().decode() for s in frame if s.startswith(b"id:"))
                return
            frame.clear()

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
        upstream = service.enter_context(serve(cli, root, env))
        proxy = stack.enter_context(origin(forward_progress))
        proxy.upstream = urlsplit(upstream).netloc
        url = f"http://127.0.0.1:{proxy.server_port}"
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

        with page.expect_response("**/actions/summarize") as admission:
            summarize.click()
        expect(status).to_contain_text("1 of 2 finished, 1 succeeded, 0 errored, 0 cancelled, 1 running")
        expect(summarize).to_be_disabled()
        page.get_by_role("button", name="Fail first item").click()
        assert len(posts) == 1, "A second submission replaced the active progress region"
        receipt = admission.value.json()
        assert admission.value.status == 202 and receipt["kind"] == "action_run"
        assert admission.value.request.headers["prefer"] == capability["prefer"]
        location = url + admission.value.headers["location"]
        assert receipt["progress"] == capability["stream"].format(run=receipt["run"])
        assert admission.value.headers["location"] == capability["status"].format(run=receipt["run"])
        assert progress_reads.get(timeout=10) == ("GET", receipt["progress"], None)
        reconnect = progress_reads.get(timeout=10)
        assert interrupted_cursor is not None
        assert reconnect == ("GET", receipt["progress"], interrupted_cursor), reconnect
        with page.expect_response(location) as final:
            release.set()
        ended = final.value.json()
        assert ended["state"] == "succeeded"
        result = ended["result"]
        assert result == {"status": 200, "body": "ok ok"}
        expect(status).to_contain_text("Action succeeded (HTTP 200).")
        expect(status).to_contain_text("2 of 2 finished, 2 succeeded, 0 errored, 0 cancelled, 0 running, 0 pending")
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
        with page.expect_response(lambda r: "/runs/" in r.url and not r.url.endswith("/progress")) as denied:
            with closing(sqlite3.connect(auth)) as db, db:
                db.execute("UPDATE auth_sessions SET expires_ms=1 WHERE actor_id='ana'")
        assert denied.value.status == 401
        expect(status).to_have_text("Sign in to read this run.", timeout=15000)
        expect(summarize).to_be_enabled()
        expect(output).to_be_empty()
        release.set()

        # A restart discards transient runs. Follow the saved receipt through the
        # shipped reader and both real 404s, without waiting for retention expiry.
        service.close()
        stack.enter_context(serve(cli, root, env, port=urlsplit(upstream).port))
        message = page.evaluate("""async ([receipt, location]) => {
            const { showRunProgress } = await import('/target/wasm/action-progress.js');
            return showRunProgress({url: document.URL, headers: new Headers({Location: location})}, receipt,
                document.querySelector('[data-corvid-form-status]'), document.querySelector('[data-corvid-form-result]'));
        }""", [receipt, location])
        assert message == "Run unavailable or expired." and len(posts) == 4
        missing_paths = {path for path, code, _ in proxy.requests if code == 404}
        assert {receipt["progress"], admission.value.headers["location"]} <= missing_paths
        print("Verified live counts, GET reconnect, success and failure results, synchronous form, session loss and missing run.")

        with temporary_project() as durable_root:
            verify_durable_resume(cli, durable_root, env, secret, browser)


def verify_durable_resume(cli, root, env, secret, browser):
    (root / "src").mkdir()
    shutil.copyfile(Path(__file__).with_name("fan_out_durable_progress.cor"), root / "src/batch.cor")
    env = dict(env, CORVID_SERVE_DATA_DIR=str(root / "state"), CORVID_TEST_MOCK_LLM="1", CORVID_TEST_MOCK_LLM_REPLIES='{"classify":"shipping"}')
    env.pop("CORVID_MODEL", None)
    context = browser.new_context()
    posts = []
    context.on("request", lambda req: posts.append(req.url) if req.method == "POST" else None)
    with serve(cli, root, env, source="src/batch.cor", for_tests=True) as url:
        auth = root / "state/auth.sqlite"
        headers = seed_session(auth, "bea", "public", secret)
        set_role(auth, "bea", "editor", True)
        context.add_cookies([{"url": url, "name": k, "value": v.value, "httpOnly": k == "corvid_session"}
                             for k, v in SimpleCookie(headers["Cookie"]).items()])
        page = context.new_page()
        page.goto(url)
        with page.expect_response("**/actions/classify_all") as admission:
            page.get_by_role("button", name="Classify").click()
        run = admission.value.json()["run"]
        status = page.get_by_role("status")
        expect(status).to_contain_text("Action waiting.", timeout=15000)
        expect(status).to_contain_text("of 2 finished")
        saved_url = page.url
        assert run in urlsplit(saved_url).fragment
        page.close()

    with serve(cli, root, env, port=urlsplit(url).port, source="src/batch.cor", for_tests=True):
        page = context.new_page()
        page.goto(saved_url)
        status = page.get_by_role("status")
        expect(status).to_contain_text("of 2 finished", timeout=15000)
        assert posts == [url + "/actions/classify_all"]
        with urlopen(url + "/.well-known/corvid") as response:
            action = next(a for a in json.load(response)["actions"] if a["name"] == "classify_all")
        cancel = action["progress"]["cancel"].format(run=run)
        reply = context.request.post(url + cancel, headers=headers)
        assert reply.status in (200, 202), reply.text()
        expect(status).to_contain_text("Action cancelled (HTTP 499).", timeout=15000)
        result = page.locator("[data-corvid-form-result]").text_content()
        assert json.loads(result)["error"] == "cancelled"
        expect(page.get_by_role("button", name="Classify")).to_be_enabled()
    context.close()
    print("Reopened a durable fan-out after closing Edge's page and restarting serve. "
          "Recovered group counts with one action POST and rendered the authorized cancellation result.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    verify(args.cli.resolve(), args.channel)
