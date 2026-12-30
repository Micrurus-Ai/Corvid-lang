//! A built server serves a `live` route as `corvid serve` does
//! (`docs/proposals/live-routes-in-a-built-server.md`, slices 1 and 2): a
//! signed-in page opens the socket, subscribes to a live query that lets
//! anyone watch, and receives the same frames, byte for byte, as rows are
//! added, moved away and added again through routes; a second subscriber
//! joins the running evaluation with its snapshot; a path no live route
//! answers is forbidden; and an opening from another origin, with another
//! protocol or without a session is refused with the same status. A route
//! that requires a signed-in caller lets in one its policy allows and
//! refuses one it does not; a query that reads `actor` gives each caller
//! their own rows; and a socket whose session ends is closed. Each server
//! runs the same requests on its own project, database and session store.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const BOARDS: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        board_member: "board.view"
        auditor: "board.audit"

database boards:
    engine: sqlite
    location: "boards.sqlite"

table Card:
    key card: Int
    board: String

type Placed:
    card: Int
    board: String

traces: none

server boards_app:
    live "/boards/{board}/cards" -> Card requires anyone:
        return Card.where(c -> c.board == path.board).order_by(c -> c.card)

    live "/boards/{board}/watched" -> Card requires permission("board.view"):
        return Card.where(c -> c.board == path.board).order_by(c -> c.card)

    live "/boards/{board}/audited" -> Card requires permission("board.audit"):
        return Card.where(c -> c.board == path.board)

    live "/my/own" -> Card requires permission("board.view"):
        return Card.where(c -> c.board == actor.id).order_by(c -> c.card)

    route POST "/cards" body Placed -> json String:
        return match Card.insert(Card(body.card, body.board)):
            Ok(row) -> "added"
            Err(_) -> "taken"

    route POST "/moves" body Placed -> json String:
        return match Card.get(body.card):
            Some(row) -> saved(Card.save(Card { board: body.board, ..row }))
            None -> "missing"

action place(card: Int, board: String) -> Result<String, String> requires permission("board.view"):
    return match Card.insert(Card(card, board)):
        Ok(row) -> Ok("placed")
        Err(_) -> Err("That card is already on a board.")

fn saved(result: Result<Card, Conflict<Card>>) -> String:
    return match result:
        Ok(row) -> "moved"
        Err(_) -> "conflict"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(out.status.success(), "corvid {args:?}:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// A project of `BOARDS`, migrated, with its session store under `state`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), BOARDS).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "boards.sqlite"]);
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

const SECRETS: [(&str, &str); 3] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

/// A port nothing listens on. The server's public address names it, since
/// a live page's socket is opened from that origin and no other.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start_served(dir: &Path) -> (Guard, u16) {
    let port = free_port();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", &format!("127.0.0.1:{port}")])
        .current_dir(dir)
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .env("CORVID_PUBLIC_URL", format!("http://127.0.0.1:{port}"))
        .envs(SECRETS)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn server_binary(dir: &Path) -> PathBuf {
    dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

fn start_built(dir: &Path) -> (Guard, u16) {
    corvid(dir, &["build", "main.cor", "--target=server"]);
    let port = free_port();
    let mut command = Command::new(server_binary(dir));
    command.env("CORVID_PORT", port.to_string())
        .env("CORVID_PUBLIC_URL", format!("http://127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .envs(SECRETS)
        .current_dir(dir)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// `POST path` with a JSON `body`, by nobody signed in; the answer's body.
fn post(port: u16, path: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(stream, "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    assert!(head.starts_with("HTTP/1.1 200"), "POST {path}: {raw}");
    body.to_string()
}

type Socket = tungstenite::WebSocket<TcpStream>;

/// Open the live socket with `cookie`, from `origin`, offering `protocol`;
/// the socket, or the status the opening was refused with.
fn open(port: u16, cookie: Option<&str>, origin: &str, protocol: &str) -> Result<Socket, u16> {
    use tungstenite::client::IntoClientRequest;
    let mut request = format!("ws://127.0.0.1:{port}/.well-known/corvid/live").into_client_request().unwrap();
    let headers = request.headers_mut();
    headers.insert("origin", origin.parse().unwrap());
    headers.insert("sec-websocket-protocol", protocol.parse().unwrap());
    if let Some(cookie) = cookie {
        headers.insert("cookie", cookie.parse().unwrap());
    }
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    match tungstenite::client(request, stream) {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(answer))) => Err(answer.status().as_u16()),
        Err(error) => panic!("the socket did not open: {error}"),
    }
}

/// The next text frame.
fn frame(socket: &mut Socket) -> String {
    loop {
        match socket.read().expect("a frame") {
            tungstenite::Message::Text(text) => return text.to_string(),
            tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_) => continue,
            other => panic!("not a text frame: {other:?}"),
        }
    }
}

/// The code the server closed the socket with, once its other frames
/// are read; a text frame first is a failure.
fn close_code(socket: &mut Socket) -> u16 {
    loop {
        match socket.read() {
            Ok(tungstenite::Message::Close(Some(frame))) => return frame.code.into(),
            Ok(tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_)) => continue,
            Ok(other) => panic!("a frame before the close: {other:?}"),
            Err(error) => panic!("the socket ended without a close frame: {error}"),
        }
    }
}

fn cookie_of(headers: &[(String, String)]) -> String {
    headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("cookie")).map(|(_, value)| value.clone()).expect("a session cookie")
}

fn send(socket: &mut Socket, text: &str) {
    socket.send(tungstenite::Message::Text(text.into())).unwrap();
}

/// What one server sends, in order: the refused openings' statuses, each
/// frame the signed-in pages receive, and the code the socket whose
/// session ended was closed with.
fn session(dir: &Path, port: u16) -> (Vec<u16>, Vec<String>, u16) {
    let ana = serve_support::seed_actor(&dir.join("state"), "ana", "board_member");
    let cookie = cookie_of(&ana);
    let token = ana.iter().find(|(name, _)| name.eq_ignore_ascii_case("x-csrf-token")).map(|(_, value)| value.clone()).expect("a CSRF token");
    let own = format!("http://127.0.0.1:{port}");
    let refused = vec![
        open(port, Some(&cookie), "https://other.example", "corvid.live.v1").err().expect("another origin is refused"),
        open(port, Some(&cookie), &own, "other").err().expect("another protocol is refused"),
        open(port, None, &own, "corvid.live.v1").err().expect("no session is refused"),
        open(port, Some("corvid_session=not-a-session"), &own, "corvid.live.v1").err().expect("an unknown session is refused"),
    ];
    let mut socket = open(port, Some(&cookie), &own, "corvid.live.v1").expect("a signed-in page opens the socket");
    let mut frames = Vec::new();
    send(&mut socket, r#"{"type":"subscribe","id":"one","path":"/boards/b1/cards"}"#);
    frames.push(frame(&mut socket));
    assert_eq!(post(port, "/cards", r#"{"card":2,"board":"b1"}"#), "\"added\"");
    frames.push(frame(&mut socket));
    // A card on another board changes nothing the page sees: the next
    // frame is the one after it.
    assert_eq!(post(port, "/cards", r#"{"card":5,"board":"b2"}"#), "\"added\"");
    assert_eq!(post(port, "/cards", r#"{"card":1,"board":"b1"}"#), "\"added\"");
    frames.push(frame(&mut socket));
    assert_eq!(post(port, "/moves", r#"{"card":2,"board":"b2"}"#), "\"moved\"");
    frames.push(frame(&mut socket));
    // A second subscriber joins the running evaluation with its snapshot.
    send(&mut socket, r#"{"type":"subscribe","id":"two","path":"/boards/b1/cards"}"#);
    frames.push(frame(&mut socket));
    send(&mut socket, r#"{"type":"unsubscribe","id":"two"}"#);
    // A path no live route answers is forbidden.
    send(&mut socket, r#"{"type":"subscribe","id":"three","path":"/nowhere"}"#);
    frames.push(frame(&mut socket));
    assert_eq!(post(port, "/moves", r#"{"card":2,"board":"b1"}"#), "\"moved\"");
    frames.push(frame(&mut socket));
    // A route that requires a signed-in caller lets in one its policy
    // allows, and refuses one it does not.
    send(&mut socket, r#"{"type":"subscribe","id":"four","path":"/boards/b1/watched"}"#);
    frames.push(frame(&mut socket));
    send(&mut socket, r#"{"type":"subscribe","id":"five","path":"/boards/b1/audited"}"#);
    frames.push(frame(&mut socket));
    // A query that reads `actor` gives each caller their own rows.
    send(&mut socket, r#"{"type":"subscribe","id":"six","path":"/my/own"}"#);
    frames.push(frame(&mut socket));
    assert_eq!(post(port, "/cards", r#"{"card":7,"board":"ana"}"#), "\"added\"");
    frames.push(frame(&mut socket));
    let other = cookie_of(&serve_support::seed_actor(&dir.join("state"), "cy", "board_member"));
    let mut theirs = open(port, Some(&other), &own, "corvid.live.v1").expect("another signed-in page opens the socket");
    send(&mut theirs, r#"{"type":"subscribe","id":"six","path":"/my/own"}"#);
    frames.push(frame(&mut theirs));
    assert_eq!(post(port, "/cards", r#"{"card":8,"board":"cy"}"#), "\"added\"");
    frames.push(frame(&mut theirs));
    // A page that opens the socket for actions calls them over it: the
    // answer comes back as the action's HTTP endpoint gives it, and the
    // change it commits reaches the page's subscription. A reply and a
    // change may come in either order, so each pair is kept sorted.
    let mut calling = open(port, Some(&cookie), &own, "corvid.live.v2").expect("a signed-in page opens the socket for actions");
    send(&mut calling, r#"{"type":"subscribe","id":"seven","path":"/boards/b3/cards"}"#);
    frames.push(frame(&mut calling));
    send(&mut calling, &format!(r#"{{"type":"call","call":1,"action":"place","input":{{"json":{{"card":20,"board":"b3"}}}},"csrf":"{token}"}}"#));
    let mut pair = vec![frame(&mut calling), frame(&mut calling)];
    pair.sort();
    frames.extend(pair);
    // An action that returns its declared error, called with a form, says
    // what a page shows.
    send(&mut calling, &format!(r#"{{"type":"call","call":2,"action":"place","input":{{"form":"card=20&board=b3"}},"csrf":"{token}"}}"#));
    frames.push(frame(&mut calling));
    send(&mut calling, r#"{"type":"call","call":3,"action":"nowhere","input":{"json":{}}}"#);
    frames.push(frame(&mut calling));
    // A call without its CSRF token is refused as the endpoint refuses it.
    send(&mut calling, r#"{"type":"call","call":4,"action":"place","input":{"json":{"card":21,"board":"b3"}}}"#);
    frames.push(frame(&mut calling));
    // A call that says two things, and a form with a field nobody
    // declared, are refused as a request that sends either is.
    send(&mut calling, &format!(r#"{{"type":"call","call":5,"action":"place","input":{{"json":{{"card":21,"card":22,"board":"b3"}}}},"csrf":"{token}"}}"#));
    frames.push(frame(&mut calling));
    send(&mut calling, &format!(r#"{{"type":"call","call":6,"action":"place","input":{{"form":"card=21&board=b3&extra=1"}},"csrf":"{token}"}}"#));
    frames.push(frame(&mut calling));
    // A socket whose session ends is closed, before any frame of cy's
    // card could reach it.
    serve_support::revoke_sessions(&dir.join("state"), "ana");
    let closed = close_code(&mut socket);
    (refused, frames, closed)
}

#[test]
fn a_built_server_serves_a_live_route_as_corvid_serve_does() {
    let served_project = project();
    let built_project = project();
    let (_served, served_port) = start_served(served_project.path());
    let (_built, built_port) = start_built(built_project.path());
    let served = session(served_project.path(), served_port);
    let built = session(built_project.path(), built_port);
    assert_eq!(served.0, vec![403, 400, 401, 401], "corvid serve's refusals");
    assert_eq!(built.0, served.0, "the built server refuses as corvid serve does");
    for (index, (served_frame, built_frame)) in served.1.iter().zip(&built.1).enumerate() {
        assert_eq!(built_frame, served_frame, "frame {index} differs");
    }
    assert_eq!(built.1.len(), served.1.len());
    // What the frames say, so a change to both servers is still seen.
    assert!(served.1[0].contains("\"type\":\"snapshot\""), "{:?}", served.1);
    assert!(served.1[3].contains("\"kind\":\"removed\""), "{:?}", served.1);
    assert!(served.1[5].contains("\"code\":\"forbidden\""), "{:?}", served.1);
    assert!(served.1[7].contains("\"id\":\"four\",\"type\":\"snapshot\""), "{:?}", served.1);
    assert!(served.1[8].contains("\"id\":\"five\"") && served.1[8].contains("forbidden"), "{:?}", served.1);
    assert!(served.1[9].contains("\"rows\":[]"), "{:?}", served.1);
    assert!(served.1[10].contains("\"board\":\"ana\""), "{:?}", served.1);
    assert!(served.1[11].contains("\"rows\":[]"), "cy does not see ana's card: {:?}", served.1);
    assert!(served.1[12].contains("\"board\":\"cy\""), "{:?}", served.1);
    assert!(served.1[13].contains("\"id\":\"seven\"") && served.1[13].contains("snapshot"), "{:?}", served.1);
    assert!(served.1[14..16].iter().any(|frame| frame.contains("\"type\":\"action_result\"") && frame.contains("\"status\":200")), "{:?}", served.1);
    assert!(served.1[14..16].iter().any(|frame| frame.contains("\"id\":\"seven\"") && frame.contains("\"kind\":\"added\"")), "{:?}", served.1);
    assert!(served.1[16].contains("\"form_error\":\"That card is already on a board.\""), "{:?}", served.1);
    assert!(served.1[17].contains("unknown_action"), "{:?}", served.1);
    assert!(served.1[18].contains("\"call\":4") && served.1[18].contains("\"status\":403"), "{:?}", served.1);
    assert!(served.1[19].contains("\"call\":5") && served.1[19].contains("\"status\":400") && served.1[19].contains("`card`: Give one value here."), "{:?}", served.1);
    assert!(served.1[20].contains("\"call\":6") && served.1[20].contains("\"status\":400") && served.1[20].contains("`extra`: This is not a field"), "{:?}", served.1);
    assert_eq!(served.2, 1008, "corvid serve closes a socket whose session ended");
    assert_eq!(built.2, served.2, "the built server closes it as corvid serve does");
}

/// What the built handler prints for a live evaluation of
/// `/boards/b1/cards`, the route table's first entry, asked `ask`.
fn evaluated(dir: &Path, ask: &str) -> serde_json::Value {
    let handler = dir.join("target").join("bin").join(if cfg!(windows) { "main-routes.exe" } else { "main-routes" });
    let mut child = Command::new(handler)
        .env("CORVID_ROUTE", "0")
        .env("CORVID_ROUTE_PATH", r#"{"board":"b1"}"#)
        .env("CORVID_ROUTE_QUERY", "")
        .env("CORVID_LIVE", "1")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the handler");
    writeln!(child.stdin.take().unwrap(), "{ask}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let printed = String::from_utf8(out.stdout).unwrap();
    serde_json::from_str(printed.lines().last().expect("an answer")).expect("the answer is JSON")
}

/// After a commit that wrote one row, a built server's evaluation reads
/// that row alone and places it among the rows it last sent, as `corvid
/// serve` re-checks written rows; the frames it sends are the parity
/// test's above.
#[test]
fn a_built_server_rereads_only_the_rows_a_commit_wrote() {
    let project = project();
    let (_built, port) = start_built(project.path());
    for card in [1, 3, 4, 5] {
        assert_eq!(post(port, "/cards", &format!(r#"{{"card":{card},"board":"b1"}}"#)), "\"added\"");
    }
    let whole = evaluated(project.path(), "{}");
    assert_eq!(whole["read"], 4, "a first evaluation reads the query whole");
    let rows = whole["rows"].as_array().unwrap().clone();
    let card_four = rows[2].clone();
    assert_eq!(card_four["card"], 4);
    let without_four: Vec<_> = rows.iter().filter(|row| row["card"] != 4).cloned().collect();
    let written = |key: &str| serde_json::json!({ "database": "boards", "tables": ["Card"], "rows": { "Card": { key: card_four["revision"] } } });
    let ask = serde_json::json!({ "previous": without_four, "commits": [written("[4]")] }).to_string();
    let rechecked = evaluated(project.path(), &ask);
    assert_eq!(rechecked["read"], 1, "only the written row was read: {rechecked}");
    assert_eq!(rechecked["rows"], whole["rows"], "it is placed where the whole query puts it");
    assert!(rechecked["frames"][0].as_str().unwrap().contains("\"kind\":\"added\",\"index\":2"), "{rechecked}");
    // When the runner answered that rows it re-checked could not be placed,
    // the server asks again with `whole` set, and the query is read whole.
    let ask = serde_json::json!({ "previous": rows, "commits": [written("[4]")], "whole": true }).to_string();
    assert_eq!(evaluated(project.path(), &ask)["read"], 4, "an ask for the query whole reads it whole");
}
