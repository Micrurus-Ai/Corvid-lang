# Transport for the generated methods below.
import json as _json
import urllib.parse as _url
import urllib.request as _http
from urllib.error import HTTPError as _HTTPError
from typing import Iterator as _Iterator


@dataclass
class CorvidRefused:
    """One value a server refused: where it is, and why."""
    path: str
    in_: str
    label: str
    message: str
    found: str
    rule: str
    missing: bool
    value: Any = None


class CorvidHTTPError(Exception):
    """A refusal outside the operation's declared Result."""

    def __init__(self, status: int, body: Any) -> None:
        self.status = status
        self.body = body
        # The server's own words, so an exception nobody caught says why.
        said = body if isinstance(body, dict) else {}
        why = [text for text in (said.get("error"), said.get("detail")) if isinstance(text, str) and text]
        super().__init__(": ".join([f"HTTP {status}", *why]))

    @property
    def code(self) -> Optional[str]:
        """The server's own name for the refusal, such as not_granted, or
        None when it gave none. Two names answer a call sent again with the
        same Idempotency-Key, both with status 409. With retry_in_progress
        the first call still runs: wait, then send it again with the same
        key. With call_stopped_part_way the first call stopped before it
        answered and may have done part of its work: tell the person so,
        look at what it did (body["run"] names its run when the server
        knows it), and only then send it again, with a new key."""
        said = self.body.get("error") if isinstance(self.body, dict) else None
        return said if isinstance(said, str) and said else None

    @property
    def refused(self) -> list[CorvidRefused]:
        """Each value the server refused, with the sentence to show beside
        its field, whether the request was refused before the action ran or
        the action itself returned a Refused. Empty for any other error."""
        listed = self.body.get("refused") if isinstance(self.body, dict) else None
        return [
            CorvidRefused(path=entry["path"], in_=entry["in"], label=entry["label"], message=entry["message"],
                          found=entry["found"], rule=entry["rule"], missing=entry["missing"], value=entry.get("value"))
            for entry in (listed if isinstance(listed, list) else [])
        ]


@dataclass
class CorvidApprovalPending:
    body: dict[str, Any]


class _NoRedirect(_http.HTTPRedirectHandler):
    def redirect_request(self, req: Any, fp: Any, code: Any, msg: Any, headers: Any, newurl: Any) -> None:
        return None


def _text(value: Any) -> str:
    if isinstance(value, dict) and "variant" in value and not value.get("fields"):
        return str(value["variant"])
    if isinstance(value, str):
        return value
    if isinstance(value, (bool, float, int)):
        return _json.dumps(value, allow_nan=False)
    raise WireError("Expected a text field or a choice without fields")


def _fields(record: Any, name: str) -> str:
    # A form and a query call a field what a JSON body calls it.
    pairs: list[tuple[str, str]] = []
    for key, value in to_json(record, name).items():
        if value is not None:
            for item in value if isinstance(value, list) else [value]:
                pairs.append((key, _text(item)))
    return _url.urlencode(pairs)


def _segment(value: Any) -> str:
    text = _text(value)
    if text in ("", ".", ".."):
        raise ValueError("A path value cannot be empty, . or ..")
    return _url.quote(text, safe="")


def _chunks(response: Any, item_type: str) -> _Iterator[Any]:
    with response:
        event = ""
        data: list[str] = []
        for raw in response:
            line = raw.decode("utf-8").rstrip("\r\n")
            if line.startswith("event:"):
                event = line[6:].strip()
            elif line.startswith("data:"):
                data.append(line[5:].lstrip())
            elif not line and data:
                payload = _json.loads("\n".join(data))
                if event == "completed":
                    return
                if event != "chunk":
                    raise WireError(f"Stream ended with {event}")
                yield from_json(payload, item_type)
                event = ""
                data.clear()
        raise WireError("Stream closed before completion")


def _grant_token(base_url: str, grant: str) -> tuple[str, bool]:
    """The grant's token, and whether it stays on this machine.

    The token is a credential, so it goes over https, or over http only to
    this machine, as `corvid act --server` sends it. No message repeats it.
    """
    token = grant.strip()
    if not token or not token.isascii() or not token.isprintable() or " " in token:
        raise ValueError("grant must be the token a grant was made with, and it is empty or not a token")
    address = _url.urlsplit(base_url)
    local = address.hostname in ("localhost", "127.0.0.1", "::1")
    if address.scheme != "https" and not (address.scheme == "http" and local):
        raise ValueError("A grant is sent only to an https:// address, or to this machine over http://, "
                         "so that nobody on the network can read it")
    return token, address.scheme == "http"


class CorvidClient:
    """Call the routes and actions at one server.

    Give `session` and `csrf` to act as a signed-in person, with everything
    they may do. Give `grant`, the token a person's grant was made with, to
    call only the actions that grant allows. A grant covers actions: a route
    is called without it, as someone who is not signed in.

    An action whose retried call the server answers once takes `retry_key`:
    1 to 255 visible characters, such as str(uuid.uuid4()). Make one for
    each thing the person asked for, and give the same one when you send
    that call again: the action runs once, and both calls get its answer.
    """

    def __init__(self, base_url: str, *, session: Optional[str] = None,
                 csrf: Optional[str] = None, timeout: Optional[float] = None,
                 grant: Optional[str] = None) -> None:
        self._base = base_url.rstrip("/")
        self._timeout = timeout
        self._grant: Optional[str] = None
        handlers: list[_http.BaseHandler] = [_NoRedirect()]
        if grant is not None:
            if session is not None or csrf is not None:
                raise ValueError("Give a grant, or a session and its csrf, not both")
            self._grant, on_this_machine = _grant_token(base_url, grant)
            if on_this_machine:
                # Never through a proxy, which would read it.
                handlers.append(_http.ProxyHandler({}))
        self._opener = _http.build_opener(*handlers)
        # A program reading a route is fetching, as a page's script does,
        # so it says so the way a browser's fetch does: an html route then
        # answers its part as written, not finished into a whole page.
        self._headers = {"Sec-Fetch-Dest": "empty"}
        if session:
            self._headers["Cookie"] = "corvid_session=" + session
            if csrf:
                self._headers["Cookie"] += "; corvid_csrf=" + csrf
                self._headers["X-CSRF-Token"] = csrf

    def _call(self, method: str, path: str, output: str, *, query: Optional[str] = None,
              body: Any = None, media: Optional[str] = None, reply: Optional[str] = None,
              returned_error_status: Union[int, tuple[int, ...], None] = None,
              action: bool = False, retry_key: Optional[str] = None) -> Any:
        headers = self._headers.copy()
        # An empty key is sent too, and the server refuses it: a caller who
        # gave one must not believe the call is protected when it is not.
        if retry_key is not None:
            headers["Idempotency-Key"] = retry_key
        # The generated method says it calls an action: an app may declare a
        # route of its own under /actions/, which a grant does not cover.
        if self._grant and action:
            headers["Authorization"] = "Bearer " + self._grant
        if query:
            path += "?" + query
        if media:
            headers["Content-Type"] = media
            if media == "application/json":
                body = _json.dumps(body, allow_nan=False).encode()
            elif media == "application/x-www-form-urlencoded":
                body = body.encode()
        request = _http.Request(self._base + path, data=body, headers=headers, method=method)
        try:
            response = self._opener.open(request, timeout=self._timeout)
        except _HTTPError as error:
            with error:
                raw = error.read()
                try:
                    value = _json.loads(raw)
                except (ValueError, UnicodeError):
                    value = raw
                # A returned Err is answered with a status the contract
                # gives it (422, or 409 for a conflict, or a case's own) and
                # is the typed Err. The body decides it: an input refused
                # before the action ran can share the status, not the shape.
                listed = (returned_error_status,) if isinstance(returned_error_status, int) else (returned_error_status or ())
                if error.code in listed and isinstance(value, dict) and value.get("tag") == "err" and "err" in value:
                    return from_json(value, output)
                raise CorvidHTTPError(error.code, value) from None
        if reply == "text/event-stream" and response.status != 202:
            return _chunks(response, output)
        with response:
            if response.status == 202:
                return CorvidApprovalPending(_json.load(response))
            if reply == "text/html":
                return response.read().decode("utf-8")
            if reply:
                return response.read()
            return from_json(_json.load(response), output)
