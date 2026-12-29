"""Run standalone book examples in disposable projects, without provider credentials."""
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from queue import Queue
from threading import Thread
from http.client import HTTPConnection, HTTPException


# Offline counterparts for tools the chapter expects the host to supply.
REFUND = """
mock refund(amount: Float, customer_id: String) -> String:
    return "refunded"

test approved_refund:
    approvals: approve all
    assert main() == "refunded"
"""

BROWSER = """
mock browser_open_scoped(width: Int, height: Int) -> Nothing:
    return

mock browser_click(button_name: String) -> Nothing:
    return

mock browser_read_text(selector: String) -> String:
    return "updated"

mock browser_capture() -> String:
    return "capture.png"

mock browser_close() -> Nothing:
    return

test the_page_is_read:
    assert main() == "updated"
"""


def programs(text, fence):
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if not fence.fullmatch(line) or " in " in line:
            continue
        end = lines.index("```", i + 1)
        body = "\n".join(lines[i+1:end]) + "\n"
        if re.search(r"^(?:public )?(?:agent main\(|server |test |eval )", body, re.M):
            yield i + 1, body


def request_path(pattern):
    """The path the check requests for a route's pattern: each `{name}` is
    `example`, and a typed number `{name: Int}` (or Float, Decimal) is `1`,
    so the route is reached and not refused for its own parameter."""
    def sample(slot):
        return "1" if slot[2] in ("Int", "Float", "Decimal") else "example"
    return re.sub(r"\{(\w+)(?:\s*:\s*(\w+))?\}", sample, pattern)


def serve(cli, source, options):
    route = re.search(r'^ +route GET "([^"]+)"', source, re.M)
    if not route:
        raise ValueError("supply an offline request for this server")
    path = request_path(route[1])
    # `--for-tests`: the stand-in model answers, which `corvid serve` only
    # allows a server started for a test.
    with subprocess.Popen([cli, "serve", "main.cor", "--for-tests", "--dev-sign-in", "--listen", "127.0.0.1:0"],
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          encoding="utf-8", errors="replace", **options) as process:
        port = Queue()
        def listen():
            for line in process.stdout:
                if line.startswith("corvid serve: listening on http://127.0.0.1:"):
                    port.put(int(line.rsplit(":", 1)[1]))
            port.put(None)
        reader = Thread(target=listen, daemon=True)
        reader.start()
        try:
            number = port.get(timeout=30)
            if not number:
                raise ValueError("server did not start")
            client = HTTPConnection("127.0.0.1", number, timeout=15)
            try:
                client.request("GET", path)
                reply = client.getresponse()
                if reply.status != 200 or not reply.read():
                    raise ValueError(f"GET {path} returned {reply.status} or no body")
            except HTTPException as error:
                raise ValueError("invalid HTTP response") from error
            finally:
                client.close()
        finally:
            if process.poll() is None:
                process.kill()
            process.wait()
            reader.join(timeout=5)


def offline_environment(home):
    """What an example runs with: no provider's key, and the stand-in model."""
    env = {k: v for k, v in os.environ.items() if k.upper() in {
        "PATH", "SYSTEMROOT", "WINDIR", "TEMP", "TMP", "TMPDIR", "LANG", "SYSTEMDRIVE",
    }}
    env.update(HOME=str(home), USERPROFILE=str(home), CORVID_MODEL="mock-1", CORVID_TEST_MOCK_LLM="1",
               CORVID_TEST_MOCK_LLM_RESPONSE="ready",
               CORVID_TEST_MOCK_LLM_REPLIES='{"classify":{"urgent":true,"reason":"late"}}')
    return env


def prepare_example(cli, root, body, chapter, env):
    """Write an example's project into `root`: `main.cor` and the files,
    tables and recordings it reads. Gives the program as written to
    `main.cor`; `env` loses the stand-in model where the example brings its
    own recording. The both-engines check (`both_engines.py`) prepares a
    book program with this too, so each is set up once, the same way."""
    options = dict(cwd=root, env=env, stdin=subprocess.DEVNULL)
    def run(*args):
        result = subprocess.run([cli, *args], timeout=45, capture_output=True, **options)
        if result.returncode:
            raise ValueError(f"{args[0]} exited with {result.returncode}")
        return result.stdout

    if "tool refund(" in body:
        body += REFUND
    if "browser_open_scoped" in body:
        body += BROWSER
    if 'from_trace "traces/golden.trace"' in body:
        (root / "traces").mkdir()
        # This pure assertion needs a valid trace with no recorded calls.
        (root / "record.cor").write_text("agent main() -> Bool:\n    return true\n", encoding="utf-8")
        run("run", "--target", "interp", "record.cor")
        traces = list((root / "target/trace").glob("*.jsonl"))
        if len(traces) != 1:
            raise ValueError("could not record the example trace")
        traces[0].rename(root / "traces/golden.trace")
    if 'io_read_text("note.txt")' in body:
        (root / "corvid.toml").write_text('[io]\nroot = "."\n', encoding="utf-8")
        (root / "note.txt").write_text("A local note.", encoding="utf-8")
    (root / "main.cor").write_text(body, encoding="utf-8")
    if "database " in body:
        run("migrate", "plan", "main.cor")
        run("migrate", "up", "--program", "main.cor")
    if "server lending_shelf:" in body:
        env.pop("CORVID_TEST_MOCK_LLM")
        env.pop("CORVID_MODEL")
        recording = re.search(r'^{"asked":.*}$', chapter, re.M)
        if not recording:
            raise ValueError("missing recorded classification")
        (root / "answers").mkdir()
        (root / "answers/classify.jsonl").write_text(recording[0] + "\n", encoding="utf-8")
        (root / "corvid.toml").write_text('[models]\nanswers = "recorded"\n', encoding="utf-8")
    return body


def entry_arguments(body):
    """What `main` is run with: `example` for its one piece of text,
    with a rule on it or not."""
    return ["example"] if re.search(r"agent main\(\w+: String(?: where [^\n]*)?\) ->", body) else []


def warnings_in(output):
    """The warning codes `corvid check` printed, each once, in order."""
    codes = re.findall(r"\[(W\d{4})\]", output.decode("utf-8", errors="replace"))
    return list(dict.fromkeys(codes))


def run_example(cli, body, chapter):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = offline_environment(tmp)
        options = dict(cwd=root, env=env, stdin=subprocess.DEVNULL)
        def run(*args):
            result = subprocess.run([cli, *args], timeout=45, capture_output=True, **options)
            if result.returncode:
                raise ValueError(f"{args[0]} exited with {result.returncode}")
            return result.stdout

        body = prepare_example(cli, root, body, chapter, env)
        # A program a reader copies from the book starts with no warning.
        # Three testers copied the first application's shape and were
        # warned (W0702) about pages the chapter itself had written.
        checked = subprocess.run([cli, "check", "main.cor"], timeout=45, capture_output=True, **options)
        warned = warnings_in((checked.stdout or b"") + (checked.stderr or b""))
        if warned:
            raise ValueError(f"`corvid check` warns about it: {', '.join(warned)}")
        if re.search(r"^(test|eval) ", body, re.M):
            run("test", "main.cor")
        elif re.search(r"^(?:public )?agent main\(", body, re.M):
            if "connector " in body:
                raise ValueError("needs a recorded connector response")
            output = run("run", "--target", "interp", "main.cor", *entry_arguments(body))
            if 'io_read_text("note.txt")' in body and json.loads(output) != {"ok": "A local note.", "tag": "ok"}:
                raise ValueError("the file example did not return the note")
        if re.search(r"^server ", body, re.M):
            serve(cli, body, options)
