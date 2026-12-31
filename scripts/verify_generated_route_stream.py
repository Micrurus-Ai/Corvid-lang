"""Exercise the generated TypeScript client against served HTTP and stream routes.

Generates the client for sdk/typescript/client/test/route_stream.cor,
type-checks it with the client's sources and the typed test program
(sdk/typescript/client/test/route-stream.ts), serves the program with
`corvid serve`, and runs the test under Node. A local proxy forwards the
first event of a stream and then drops the connection, so the lost-
connection case goes over a real socket rather than a stubbed fetch.
CI runs it in the market watchlist job, which has Node and `tsc`.

    python scripts/verify_generated_route_stream.py --cli target/debug/corvid \
        --tsc path/to/node_modules/typescript/bin/tsc
"""
import argparse
from contextlib import closing, ExitStack
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import urlsplit

from serve_test_session import seed_session
from verify_reading_list import serve

ROOT = Path(__file__).resolve().parents[1]
SDK = ROOT / "sdk/typescript/client"


def build(cli, root, tsc):
    modules = root / "modules"
    shutil.copytree(SDK / "src", modules)
    subprocess.run([cli, "contract", "ts-client", SDK / "test/route_stream.cor", "--out", modules], check=True)
    shutil.copyfile(SDK / "test/route-stream.ts", modules / "route-stream.ts")
    # Resolve the package to the local sources for this unbundled test, and
    # name the generated types module the way Node's ESM loader needs.
    api = modules / "api.ts"
    api.write_text(api.read_text(encoding="utf-8")
                   .replace('"@corvid-lang/client"', '"./index.js"')
                   .replace('from "./types"', 'from "./types.js"'), encoding="utf-8")
    (root / "package.json").write_text(json.dumps({"type": "module"}))
    (modules / "tsconfig.json").write_text(json.dumps({"compilerOptions": {
        "target": "ES2022", "module": "ESNext", "moduleResolution": "Bundler",
        "lib": ["ES2022", "DOM", "DOM.AsyncIterable"], "strict": True, "outDir": "../js",
    }}))
    compiler = ["node", str(tsc)] if tsc else [shutil.which("tsc") or "tsc"]
    subprocess.run([*compiler, "-p", modules], check=True)


def said(log):
    log.seek(0)
    return log.read()


def dropping_proxy(upstream_port):
    """Forward a stream's first event, then drop the connection mid-body."""

    class Proxy(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self):
            upstream = HTTPConnection("127.0.0.1", upstream_port, timeout=10)
            upstream.request("GET", self.path, headers={"Accept": "text/event-stream"})
            reply = upstream.getresponse()
            first = b""
            while not first.endswith(b"\n\n"):
                line = reply.fp.readline()
                if not line:
                    break
                first += line if not line.strip() or b":" in line else b""
            self.send_response(reply.status)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            self.wfile.write(b"%x\r\n%s\r\n" % (len(first), first))
            self.wfile.flush()
            # No terminating chunk: the socket closes mid-body.
            self.connection.shutdown(socket.SHUT_RDWR)
            self.close_connection = True
            upstream.close()

        def log_message(self, *args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Proxy)
    Thread(target=server.serve_forever, daemon=True).start()
    return server


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--tsc", type=Path, help="TypeScript bin/tsc JavaScript entrypoint")
    args = parser.parse_args()
    cli = args.cli.resolve()
    with TemporaryDirectory() as tmp, ExitStack() as stack:
        root = Path(tmp)
        build(cli, root, args.tsc.resolve() if args.tsc else None)
        log = open(root / "serve.log", "w+")
        stack.callback(log.close)
        # Once the server has stopped: what it said, when a check failed.
        stack.push(lambda failure, *_: failure and print("server log:\n" + said(log), file=sys.stderr))
        secret = secrets.token_hex(32)
        state = root / "state"
        env = dict(os.environ, CORVID_HTTP_ALLOW="api.example.com", NO_PROXY="127.0.0.1",
                   CORVID_SERVE_DATA_DIR=str(state), CORVID_CSRF_SECRET=secret,
                   CORVID_OAUTH_GOOGLE_CLIENT_ID="fixture", CORVID_OAUTH_GOOGLE_CLIENT_SECRET="fixture")
        url = stack.enter_context(serve(cli, ROOT, env, source=SDK / "test/route_stream.cor", mode="real", log=log))
        port = urlsplit(url).port
        proxy = dropping_proxy(port)
        stack.callback(proxy.shutdown)
        # Send the complete small request in one write so an early MIME refusal
        # does not race the client's still-streaming multipart body on Windows.
        contents = (b'--corvid\r\nContent-Disposition: form-data; name="file"; filename="x.png"\r\n'
                    b'Content-Type: image/png\r\n\r\nx\r\n--corvid--\r\n')
        with closing(HTTPConnection("127.0.0.1", port, timeout=5)) as connection:
            connection.request("POST", "/files", contents, {"Content-Type": "multipart/form-data; boundary=corvid"})
            response = connection.getresponse()
            assert response.status == 400 and json.load(response)["error"] == "unsupported_media_type"
        session = seed_session(state / "auth.sqlite", "route-reader", "public", secret)
        run = subprocess.run(["node", root / "js/route-stream.js", url,
                              f"http://127.0.0.1:{proxy.server_port}"],
                             env=dict(os.environ, CORVID_TEST_COOKIE=session["Cookie"]), timeout=120)
        if run.returncode:
            raise RuntimeError(f"generated client failed ({run.returncode})")
        assert "http://127.0.0.1:9/Users/ops/vault/notes/7" in said(log), "the operator's log keeps the full error"


if __name__ == "__main__":
    main()
