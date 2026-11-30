"""Probe async admission on a permission-checked fan-out using corvid serve."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import secrets
import shutil
from tempfile import gettempdir
from urllib.request import Request, urlopen

from serve_test_session import seed_session, set_role
from verify_reading_list import serve


SOURCE = """identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("project")
    roles:
        reader: "pages.read"

action next_pages(count: Int) -> List<Int> requires permission("pages.read"):
    return parallel for page in range(0, count), at most 2:
        page + 1

traces: none

server pages:
    route GET "/" -> html:
        return "Pages"
"""


@contextmanager
def temporary_project():
    # Inherit the temp directory's ACL so the child CLI can access its project.
    root = Path(gettempdir()) / ("corvid-fan-out-" + secrets.token_hex(16))
    root.mkdir()
    try:
        yield root
    finally:
        shutil.rmtree(root)


def check(cli):
    with temporary_project() as root:
        (root / "src").mkdir()
        (root / "src/main.cor").write_text(SOURCE, encoding="utf-8")
        secret = secrets.token_hex(32)
        env = dict(os.environ, CORVID_SERVE_DATA_DIR=str(root / "sessions"),
                   CORVID_CSRF_SECRET=secret, CORVID_OAUTH_GOOGLE_CLIENT_ID="test",
                   CORVID_OAUTH_GOOGLE_CLIENT_SECRET="test")
        with serve(cli, root, env) as url:
            auth = root / "sessions/auth.sqlite"
            headers = seed_session(auth, "reader", "project", secret)
            set_role(auth, "reader", "reader", True)
            headers.update({"Prefer": "respond-async", "Content-Type": "application/json"})
            request = Request(url + "/actions/next_pages", data=b'{"count":4}', headers=headers)
            with urlopen(request, timeout=15) as reply:
                body = json.load(reply)
                if reply.status == 200 and body == [1, 2, 3, 4]:
                    raise SystemExit("Authorized fan-out returned HTTP 200 and [1, 2, 3, 4]; no async run receipt.")
                assert reply.status == 202 and body["kind"] == "action_run", (reply.status, body)
                assert body["run"] and body["progress"] and reply.headers["Location"]
                print("Authorized fan-out returned an async run receipt.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    check(parser.parse_args().cli.resolve())
