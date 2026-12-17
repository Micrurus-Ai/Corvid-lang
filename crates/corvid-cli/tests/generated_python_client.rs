//! Exercise every generated operation against its own server.
mod serve_support;

use std::process::Command;

const APP: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

type Card:
    title: String where not_blank

type Filter:
    term: String

action save(card: Card) -> Card requires anyone:
    return card

action lend(days: Int) -> Result<Int, String> requires anyone:
    if days > 30:
        return Err("too long")
    return Ok(days)

action identify(by: Caller) -> String requires authenticated:
    return by.display_name

agent changes() -> Stream<Card>:
    yield Card("first")
    yield Card("last")

action follow() -> Stream<Card> requires anyone:
    return changes()

traces: none

server board:
    route GET "/cards/{id: Int}" query Filter -> json Card:
        return Card(query.term + path.id.to_string())

    route POST "/cards" body Card -> json Card:
        return body

    route POST "/show" form Filter -> html:
        return body.term

    route GET "/changes" -> json Stream<Card>:
        return changes()
"#;

#[test]
fn every_generated_call_reaches_its_server() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let generated = Command::new(cli)
        .args([
            "generate",
            "sdk",
            "main.cor",
            "--language",
            "python",
            "--out",
            "sdk",
        ])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(generated.success());
    let (mut child, port) = serve_support::serve_on_its_own_port(
        Command::new(cli)
            .args([
                "serve",
                "main.cor",
                "--dev-sign-in",
                "--listen",
                "127.0.0.1:0",
            ])
            .env("CORVID_SERVE_DATA_DIR", data)
            .current_dir(dir.path()),
    );
    let result = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .current_dir(dir.path().join("sdk"))
        .env("APP_URL", format!("http://127.0.0.1:{port}"))
        .args(["-c", r#"
from models import Card, Filter, CorvidClient, CorvidHTTPError, Ok, Err
from http.cookies import SimpleCookie
from http.client import HTTPConnection
import os

connection = HTTPConnection(os.environ["APP_URL"].split("//")[1])
connection.request("POST", "/auth/dev", "name=ana", {"Content-Type": "application/x-www-form-urlencoded"})
response = connection.getresponse()
assert response.status == 302
cookies = SimpleCookie()
for cookie in response.headers.get_all("Set-Cookie"):
    cookies.load(cookie)
connection.close()
client = CorvidClient(os.environ["APP_URL"], session=cookies["corvid_session"].value,
                      csrf=cookies["corvid_csrf"].value)
assert client.identify() == "ana"
card = Card("A & B")
assert client.get_cards_id(7, Filter(card.title)) == Card("A & B7")
assert client.post_cards(card) == card
assert client.post_show(Filter("a + b")) == "a + b"
assert client.save(card) == card
assert client.lend(5) == Ok(5)
assert client.lend(31) == Err("too long")
for stream in (client.get_changes(), client.follow()):
    assert list(stream) == [Card("first"), Card("last")]
try:
    client.save(Card(""))
except CorvidHTTPError as error:
    assert error.status == 400 and error.body["refused"][0]["path"] == "title"
else:
    raise AssertionError("a blank title was accepted")
"#])
        .status();
    let _ = child.kill();
    let _ = child.wait();
    assert!(result.unwrap().success());
}
