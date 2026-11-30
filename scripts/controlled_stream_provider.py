"""Local streaming model whose output and disconnects the test controls."""
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import queue
from threading import Event, Thread


@contextmanager
def controlled_provider():
    calls = queue.Queue()
    shutdown = Event()

    class Provider(BaseHTTPRequestHandler):
        def do_POST(self):
            payload = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            assert self.path == "/v1/chat/completions" and payload["stream"]
            commands, closed = queue.Queue(), Event()
            calls.put((commands, closed))
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            try:
                while not shutdown.is_set():
                    try:
                        command = commands.get(timeout=0.1)
                    except queue.Empty:
                        self.wfile.write(b": keepalive\n\n")
                        self.wfile.flush()
                        continue
                    if command is None:
                        return
                    if command == "DONE":
                        self.wfile.write(b"data: [DONE]\n\n")
                        return
                    event = {"choices": [{"delta": {"content": command}}]}
                    self.wfile.write(("data: " + json.dumps(event) + "\n\n").encode())
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                pass
            finally:
                closed.set()

    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as provider:
        Thread(target=provider.serve_forever, daemon=True).start()
        try:
            yield provider.server_port, calls
        finally:
            shutdown.set()
            provider.shutdown()
