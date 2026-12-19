// The live socket of a server `corvid build --target=server` makes, for a
// program with a `live` route (`docs/proposals/live-routes-in-a-built-server.md`).
// This file is a template, never compiled as part of corvid-driver:
// `live_socket_render` fills each name between double underscores from the runtime's own
// constants and appends it to the generated server.
//
// Corvid's logic runs in the route runner. The listening runner checks
// each socket's origin and session and hears other processes' commits. A
// live evaluation's runner decides whether a commit concerns its query
// and writes the frames. This module only carries bytes, following
// `corvid serve`'s transport (`serve_cmd/live/mod.rs`, `connection.rs`,
// `shared.rs`), which `native_live_routes` holds it to.
mod live {
    use super::{BAD_REQUEST_EXIT, FORBIDDEN_EXIT, HANDLER, SIGNS_IN, UNAUTHENTICATED_EXIT};
    use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use serde::Deserialize;
    use std::collections::{BTreeMap, HashMap};
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
    use std::time::Duration;
    use tokio::sync::{broadcast, mpsc, oneshot, watch};
    use tokio::time::{sleep_until, timeout, timeout_at, Instant};

    pub const PATH: &str = __PATH__;
    const PROTOCOL: &str = __PROTOCOL__;
    const ACTION_PROTOCOL: &str = __ACTION_PROTOCOL__;
    const IDLE: Duration = Duration::from_secs(__IDLE_SECONDS__);
    const BACKLOG: usize = __BACKLOG__;
    const MOST_MESSAGE_BYTES: usize = __MOST_MESSAGE_BYTES__;
    const CLOSE_SHUTDOWN: u16 = __CLOSE_SHUTDOWN__;
    const CLOSE_PROTOCOL: u16 = __CLOSE_PROTOCOL__;
    const CLOSE_SESSION_ENDED: u16 = __CLOSE_SESSION_ENDED__;
    const CLOSE_UNAVAILABLE: u16 = __CLOSE_UNAVAILABLE__;
    const LIVE_ENV: &str = __LIVE_ENV__;
    const LISTEN_ENV: &str = __LISTEN_ENV__;
    const SESSION_LINE: &str = __SESSION_LINE__;
    pub const COMMITTED_LINE: &str = __COMMITTED_LINE__;
    pub const REPORT_COMMITS_ENV: &str = __REPORT_COMMITS_ENV__;
    const UNKNOWN_ACTION: (u16, &str, &str) = __UNKNOWN_ACTION__;
    /// The route runner's entries that are `live` declarations: a page
    /// subscribes to them, and no request is answered by them.
    pub const ENTRIES: &[usize] = &[__ENTRIES__];
    /// The live entries that require a signed-in caller: each subscription
    /// to one is authorized first, as `corvid serve` authorizes it.
    const SIGNED_IN: &[usize] = &[__SIGNED_IN__];

    /// The listening runner: where the server writes, and who waits on
    /// what it says.
    struct Listener {
        stdin: Mutex<std::process::ChildStdin>,
        openings: Mutex<HashMap<u64, oneshot::Sender<(bool, String)>>>,
        sessions: Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>,
    }

    static LISTENER: OnceLock<Listener> = OnceLock::new();
    static COMMITS: OnceLock<broadcast::Sender<serde_json::Value>> = OnceLock::new();
    static SHUTDOWN: OnceLock<watch::Sender<bool>> = OnceLock::new();
    static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn commits() -> &'static broadcast::Sender<serde_json::Value> {
        COMMITS.get_or_init(|| broadcast::channel(1024).0)
    }

    fn shutdown() -> &'static watch::Sender<bool> {
        SHUTDOWN.get_or_init(|| watch::channel(false).0)
    }

    /// Close every open socket, as the server stops.
    pub fn shut_down() {
        let _ = shutdown().send(true);
    }

    /// A commit a runner reported.
    pub fn heard(commit: &str) {
        if let Ok(commit) = serde_json::from_str(commit.trim()) {
            let _ = commits().send(commit);
        }
    }

    /// Start the listening runner, which stays running while the server
    /// does.
    pub fn start() -> std::io::Result<()> {
        let mut child = Command::new(HANDLER)
            .env(LISTEN_ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().expect("the listener's input is piped");
        let stderr = child.stderr.take().expect("the listener's errors are piped");
        let _ = LISTENER.set(Listener { stdin: Mutex::new(stdin), openings: Mutex::default(), sessions: Mutex::default() });
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(commit) = line.strip_prefix(COMMITTED_LINE) {
                    heard(commit);
                } else if let Some(said) = line.strip_prefix(SESSION_LINE) {
                    session_said(said);
                } else {
                    eprintln!("{line}");
                }
            }
            // No session can be watched any more: every socket closes.
            eprintln!("corvid server: the live listener stopped, so open live sockets are closed");
            if let Some(listener) = LISTENER.get() {
                lock(&listener.openings).clear();
                lock(&listener.sessions).clear();
            }
            let _ = child.wait();
        });
        Ok(())
    }

    #[derive(Deserialize)]
    struct Said {
        socket: u64,
        #[serde(default)]
        origin: Option<bool>,
        state: String,
    }

    fn session_said(said: &str) {
        let (Some(listener), Ok(said)) = (LISTENER.get(), serde_json::from_str::<Said>(said.trim())) else { return };
        match said.origin {
            Some(origin) => {
                if let Some(opened) = lock(&listener.openings).remove(&said.socket) {
                    let _ = opened.send((origin, said.state));
                }
            }
            None => {
                if let Some(session) = lock(&listener.sessions).get(&said.socket) {
                    let _ = session.send(said.state);
                }
            }
        }
    }

    fn tell(listener: &Listener, line: serde_json::Value) {
        let mut stdin = lock(&listener.stdin);
        let _ = writeln!(stdin, "{line}");
        let _ = stdin.flush();
    }

    /// Forget a socket, and tell the listener to stop watching its session.
    fn closed(socket: u64) {
        if let Some(listener) = LISTENER.get() {
            lock(&listener.openings).remove(&socket);
            lock(&listener.sessions).remove(&socket);
            tell(listener, serde_json::json!({ "socket": socket, "closed": true }));
        }
    }

    /// The only value of header `name`, or `None` when it is absent,
    /// repeated or not text.
    fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
        let mut values = headers.get_all(name).iter();
        let value = values.next()?.to_str().ok()?;
        values.next().is_none().then_some(value)
    }

    /// Open a socket as `corvid serve` does: the origin, then the
    /// subprotocol, then a signed-in session.
    pub async fn upgrade(headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
        let Some(listener) = LISTENER.get() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let socket = NEXT_SOCKET.fetch_add(1, Ordering::Relaxed);
        let (opened, opening) = oneshot::channel();
        let (session_changes, session) = mpsc::unbounded_channel();
        lock(&listener.openings).insert(socket, opened);
        lock(&listener.sessions).insert(socket, session_changes);
        let cookie: Vec<String> = headers.get_all("cookie").iter().filter_map(|value| value.to_str().ok()).map(str::to_string).collect();
        tell(listener, serde_json::json!({
            "socket": socket,
            "host": single_header(&headers, "host"),
            "origin": single_header(&headers, "origin"),
            "cookie": (!cookie.is_empty()).then(|| cookie.join("; ")),
        }));
        let refuse = |status: StatusCode| {
            closed(socket);
            status.into_response()
        };
        let Ok(Ok((same_origin, state))) = timeout(IDLE, opening).await else {
            return refuse(StatusCode::SERVICE_UNAVAILABLE);
        };
        if !same_origin {
            return refuse(StatusCode::FORBIDDEN);
        }
        let offered = single_header(&headers, "sec-websocket-protocol").unwrap_or("");
        let protocol = [ACTION_PROTOCOL, PROTOCOL]
            .into_iter()
            .find(|supported| offered.split(',').any(|value| value.trim() == *supported));
        let Some(protocol) = protocol else {
            return refuse(StatusCode::BAD_REQUEST);
        };
        if protocol == ACTION_PROTOCOL && headers.contains_key("authorization") {
            return refuse(StatusCode::FORBIDDEN);
        }
        if !SIGNS_IN {
            return refuse(StatusCode::SERVICE_UNAVAILABLE);
        }
        if state != "active" {
            return refuse(StatusCode::UNAUTHORIZED);
        }
        let calls = protocol == ACTION_PROTOCOL;
        let ws = if calls { ws.max_message_size(MOST_MESSAGE_BYTES).max_frame_size(MOST_MESSAGE_BYTES) } else { ws };
        // The credentials each subscription is authorized with. They stay
        // in this server, and reach a runner only on its standard input.
        let cookie = (!cookie.is_empty()).then(|| cookie.join("; "));
        ws.protocols([protocol]).on_upgrade(move |ws| connection(ws, socket, calls, session, cookie))
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "lowercase")]
    #[allow(dead_code)]
    enum Input {
        Json(serde_json::Value),
        Form(String),
    }

    /// What a page sends, as `corvid serve` reads it.
    #[derive(Debug, Deserialize)]
    #[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
    #[allow(dead_code)]
    enum Request {
        Call { call: u64, action: String, input: Input, csrf: Option<String> },
        Subscribe { id: String, path: String },
        Unsubscribe { id: String },
    }

    fn parse(text: &str) -> Option<Request> {
        let request: Request = serde_json::from_str(text).ok()?;
        let id = match &request {
            Request::Call { call, .. } => return (*call > 0).then_some(request),
            Request::Subscribe { id, path } => {
                if !path.starts_with('/')
                    || path.starts_with("//")
                    || path.contains(['?', '#', '\\'])
                    || path.parse::<axum::http::uri::PathAndQuery>().is_err()
                {
                    return None;
                }
                id
            }
            Request::Unsubscribe { id } => id,
        };
        (!id.is_empty()).then_some(request)
    }

    #[derive(Clone, Copy, Debug)]
    enum Failure {
        Forbidden,
        /// The session no longer names a signed-in caller.
        InvalidSession,
        Unavailable,
    }

    fn forbidden(id: &str) -> String {
        serde_json::json!({ "type": "error", "id": id, "code": "forbidden" }).to_string()
    }

    /// A frame for subscription `id`: its id, then the frame as the runner
    /// wrote it.
    fn with_id(id: &str, frame: &str) -> String {
        let id = serde_json::to_string(id).unwrap_or_default();
        match frame.strip_prefix('{') {
            Some(rest) if rest.trim_start().starts_with('}') => format!("{{\"id\":{id}}}"),
            Some(rest) => format!("{{\"id\":{id},{rest}"),
            None => frame.to_string(),
        }
    }

    /// The live declaration a path names, by its runner entry, with its
    /// segments.
    fn resolve(path: &str) -> Option<(usize, String)> {
        super::match_route(path).into_iter().find(|(index, _)| ENTRIES.contains(index))
    }

    type Delivery = (String, u64, Result<String, Failure>);

    /// A page's subscriptions: each id's path, and the task that forwards
    /// its frames, under a generation so a frame of a closed subscription
    /// is never sent.
    struct Page {
        paths: BTreeMap<String, String>,
        running: HashMap<String, (u64, tokio::task::AbortHandle)>,
        generation: u64,
        cookie: Arc<Option<String>>,
    }

    impl Page {
        fn stop(&mut self, id: &str) {
            if let Some((_, task)) = self.running.remove(id) {
                task.abort();
            }
        }

        fn remove(&mut self, id: &str) {
            self.paths.remove(id);
            self.stop(id);
        }

        fn stop_all(&mut self) {
            for (_, (_, task)) in self.running.drain() {
                task.abort();
            }
        }

        fn open(&mut self, id: &str, deliveries: &mpsc::UnboundedSender<Delivery>) -> Option<String> {
            let Some((index, segments)) = resolve(&self.paths[id]) else {
                self.remove(id);
                return Some(forbidden(id));
            };
            self.generation += 1;
            let generation = self.generation;
            let task = tokio::spawn(subscription(index, segments, self.cookie.clone(), id.to_string(), generation, deliveries.clone()));
            self.running.insert(id.to_string(), (generation, task.abort_handle()));
            None
        }

        fn current(&self, id: &str, generation: u64) -> bool {
            self.running.get(id).is_some_and(|(running, _)| *running == generation)
        }
    }

    async fn connection(mut ws: WebSocket, socket: u64, calls: bool, mut session: mpsc::UnboundedReceiver<String>, cookie: Option<String>) {
        let mut stopping = shutdown().subscribe();
        let mut page = Page { paths: BTreeMap::new(), running: HashMap::new(), generation: 0, cookie: Arc::new(cookie) };
        let outcome = tokio::select! {
            _ = stopping.wait_for(|stop| *stop) => Err(CLOSE_SHUTDOWN),
            outcome = process(&mut ws, calls, &mut session, &mut page) => outcome,
        };
        page.stop_all();
        closed(socket);
        if let Err(code) = outcome {
            let frame = CloseFrame { code, reason: "".into() };
            let _ = timeout(IDLE, ws.send(Message::Close(Some(frame)))).await;
        }
    }

    async fn process(ws: &mut WebSocket, calls: bool, session: &mut mpsc::UnboundedReceiver<String>, page: &mut Page) -> Result<(), u16> {
        let (deliveries, mut delivered) = mpsc::unbounded_channel::<Delivery>();
        let mut last_call = 0;
        let mut refresh: Vec<String> = Vec::new();
        let mut deadline = Instant::now() + IDLE;
        let mut waiting_for_pong = false;
        loop {
            let outgoing = if Instant::now() >= deadline {
                if waiting_for_pong {
                    return Err(CLOSE_PROTOCOL);
                }
                waiting_for_pong = true;
                deadline = Instant::now() + IDLE;
                Some(Message::Ping(Vec::new()))
            } else if let Some(id) = refresh.pop() {
                page.open(&id, &deliveries).map(Message::Text)
            } else {
                tokio::select! {
                    said = session.recv() => match said.as_deref() {
                        // The session's authority may differ: every
                        // subscription is authorized and opened again.
                        Some("changed") => {
                            page.stop_all();
                            refresh = page.paths.keys().rev().cloned().collect();
                            continue;
                        }
                        Some(_) => return Err(CLOSE_SESSION_ENDED),
                        None => return Err(CLOSE_UNAVAILABLE),
                    },
                    _ = sleep_until(deadline) => continue,
                    message = ws.recv() => {
                        if !waiting_for_pong {
                            deadline = Instant::now() + IDLE;
                        }
                        match message {
                            Some(Ok(Message::Text(text))) => match parse(&text).ok_or(CLOSE_PROTOCOL)? {
                                Request::Call { call, .. } => {
                                    if !calls || call <= last_call {
                                        return Err(CLOSE_PROTOCOL);
                                    }
                                    last_call = call;
                                    // This program has no actions.
                                    let (status, code, detail) = UNKNOWN_ACTION;
                                    let body = serde_json::json!({ "error": code, "detail": detail }).to_string();
                                    Some(Message::Text(serde_json::json!({ "type": "action_result", "call": call, "status": status, "body": body, "run": null }).to_string()))
                                }
                                Request::Subscribe { id, path } if !page.paths.contains_key(&id) => {
                                    page.paths.insert(id.clone(), path);
                                    page.open(&id, &deliveries).map(Message::Text)
                                }
                                Request::Unsubscribe { id } if page.paths.contains_key(&id) => {
                                    page.remove(&id);
                                    None
                                }
                                _ => return Err(CLOSE_PROTOCOL),
                            },
                            Some(Ok(Message::Pong(payload))) => {
                                if payload.is_empty() {
                                    waiting_for_pong = false;
                                    deadline = Instant::now() + IDLE;
                                }
                                None
                            }
                            Some(Ok(Message::Ping(_))) => None,
                            Some(Ok(Message::Close(_))) | None => return Ok(()),
                            Some(Err(_)) | Some(Ok(Message::Binary(_))) => return Err(CLOSE_PROTOCOL),
                        }
                    }
                    Some((id, generation, result)) = delivered.recv() => {
                        if !page.current(&id, generation) {
                            continue;
                        }
                        match result {
                            Ok(frame) => Some(Message::Text(with_id(&id, &frame))),
                            Err(Failure::Forbidden) => {
                                page.remove(&id);
                                Some(Message::Text(forbidden(&id)))
                            }
                            Err(Failure::InvalidSession) => return Err(CLOSE_SESSION_ENDED),
                            Err(Failure::Unavailable) => return Err(CLOSE_UNAVAILABLE),
                        }
                    }
                }
            };
            if let Some(message) = outgoing {
                timeout_at(deadline, ws.send(message)).await.map_err(|_| CLOSE_PROTOCOL)?.map_err(|_| CLOSE_UNAVAILABLE)?;
                if !waiting_for_pong {
                    deadline = Instant::now() + IDLE;
                }
            }
        }
    }

    /// One evaluation's frames, or why it ended.
    type Step = Arc<Result<Vec<String>, Failure>>;

    /// What makes two subscriptions see the same rows: the declaration,
    /// its path's segments, and the caller when the query reads `actor`.
    type Key = (usize, String, Option<String>);

    struct Shared {
        sender: broadcast::Sender<Step>,
        /// The snapshot of the last evaluation; `None` until the first
        /// finishes.
        latest: Option<String>,
        task: tokio::task::AbortHandle,
    }

    fn running() -> MutexGuard<'static, HashMap<Key, Shared>> {
        static RUNNING: OnceLock<Mutex<HashMap<Key, Shared>>> = OnceLock::new();
        lock(RUNNING.get_or_init(Mutex::default))
    }

    /// A subscriber's place in a shared evaluation; the last one to leave
    /// stops it.
    struct Member {
        key: Key,
        receiver: Option<broadcast::Receiver<Step>>,
    }

    impl Drop for Member {
        fn drop(&mut self) {
            let mut running = running();
            self.receiver = None;
            if running.get(&self.key).is_some_and(|shared| shared.sender.receiver_count() == 0) {
                if let Some(shared) = running.remove(&self.key) {
                    shared.task.abort();
                }
            }
        }
    }

    /// Forward one subscription's frames: the current snapshot when the
    /// evaluation has one, then each evaluation's frames; a fresh snapshot
    /// for a subscriber too far behind.
    async fn subscription(index: usize, segments: String, cookie: Arc<Option<String>>, id: String, generation: u64, deliveries: mpsc::UnboundedSender<Delivery>) {
        let send = |result: Result<String, Failure>| deliveries.send((id.clone(), generation, result)).is_ok();
        let caller = if SIGNED_IN.contains(&index) {
            match authorize(index, segments.clone(), cookie).await {
                Ok(caller) => caller,
                Err(failure) => {
                    send(Err(failure));
                    return;
                }
            }
        } else {
            Authorized::default()
        };
        let key = (index, segments, caller.key);
        let actor = caller.actor;
        let (receiver, latest) = {
            let mut running = running();
            let shared = running.entry(key.clone()).or_insert_with(|| {
                let (sender, _) = broadcast::channel(BACKLOG);
                let task = tokio::spawn(evaluate(key.clone(), actor, sender.clone()));
                Shared { sender, latest: None, task: task.abort_handle() }
            });
            (shared.sender.subscribe(), shared.latest.clone())
        };
        let mut member = Member { key, receiver: Some(receiver) };
        if let Some(snapshot) = latest {
            if !send(Ok(snapshot)) {
                return;
            }
        }
        loop {
            let step = match member.receiver.as_mut().expect("held until dropped").recv().await {
                Ok(step) => step,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let resynced = {
                        let running = running();
                        running.get(&member.key).map(|shared| (shared.sender.subscribe(), shared.latest.clone()))
                    };
                    let Some((receiver, latest)) = resynced else {
                        send(Err(Failure::Unavailable));
                        return;
                    };
                    member.receiver = Some(receiver);
                    if let Some(snapshot) = latest {
                        if !send(Ok(snapshot)) {
                            return;
                        }
                    }
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    send(Err(Failure::Unavailable));
                    return;
                }
            };
            match step.as_ref() {
                Ok(frames) => {
                    for frame in frames {
                        if !send(Ok(frame.clone())) {
                            return;
                        }
                    }
                }
                Err(failure) => {
                    send(Err(*failure));
                    return;
                }
            }
        }
    }

    /// What a live evaluation's runner printed.
    #[derive(Deserialize)]
    struct Evaluated {
        #[serde(default)]
        unchanged: bool,
        #[serde(default)]
        rows: Option<serde_json::Value>,
        #[serde(default)]
        snapshot: Option<String>,
        #[serde(default)]
        frames: Vec<String>,
        #[serde(default)]
        frames_unsettled: Vec<String>,
    }

    /// Ask a route runner about live entry `index` at `segments`, with
    /// `ask` on its standard input, and read what it printed. A refusal is
    /// read as `corvid serve` reads a subscription's: a caller the policy
    /// refused, or a path that does not read, is forbidden; no signed-in
    /// caller ends the session.
    async fn run_live<T: serde::de::DeserializeOwned + Send + 'static>(index: usize, segments: String, ask: String) -> Result<T, Failure> {
        tokio::task::spawn_blocking(move || {
            let mut child = Command::new(HANDLER)
                .env("CORVID_ROUTE", index.to_string())
                .env("CORVID_ROUTE_PATH", &segments)
                .env("CORVID_ROUTE_QUERY", "")
                .env(LIVE_ENV, "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|_| Failure::Unavailable)?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = writeln!(stdin, "{ask}");
            }
            let out = child.wait_with_output().map_err(|_| Failure::Unavailable)?;
            match out.status.code() {
                Some(code) if code == BAD_REQUEST_EXIT || code == FORBIDDEN_EXIT => return Err(Failure::Forbidden),
                Some(code) if code == UNAUTHENTICATED_EXIT => return Err(Failure::InvalidSession),
                _ if !out.status.success() => {
                    eprintln!("corvid server: a live query failed: {}", String::from_utf8_lossy(&out.stderr).trim());
                    return Err(Failure::Unavailable);
                }
                _ => {}
            }
            serde_json::from_slice(&out.stdout).map_err(|_| Failure::Unavailable)
        })
        .await
        .unwrap_or(Err(Failure::Unavailable))
    }

    /// Who a subscription watches as, once its route's policy let them in:
    /// the caller, and the key that keeps their rows from another
    /// caller's when the query reads `actor`.
    #[derive(Deserialize, Default)]
    struct Authorized {
        #[serde(default)]
        actor: Option<serde_json::Value>,
        #[serde(default)]
        key: Option<String>,
    }

    /// Check the socket's caller against live entry `index`'s policy in a
    /// route runner, as `corvid serve` checks a subscription.
    async fn authorize(index: usize, segments: String, cookie: Arc<Option<String>>) -> Result<Authorized, Failure> {
        let ask = serde_json::json!({ "authorize": { "cookie": cookie.as_deref() } }).to_string();
        run_live(index, segments, ask).await
    }

    /// Run a shared query once, then once per batch of commits, as
    /// `corvid serve`'s evaluation does.
    async fn evaluate(key: Key, actor: Option<serde_json::Value>, sender: broadcast::Sender<Step>) {
        let mut commits = commits().subscribe();
        let mut previous: Option<serde_json::Value> = None;
        let mut pending: Vec<serde_json::Value> = Vec::new();
        loop {
            let ask = serde_json::json!({ "previous": previous, "commits": pending, "actor": actor }).to_string();
            let evaluated: Result<Evaluated, Failure> = run_live(key.0, key.1.clone(), ask).await;
            // Whether a newer commit waits, decided once the read is done.
            let settled = commits.is_empty();
            {
                let mut running = running();
                match evaluated {
                    Ok(evaluated) if evaluated.unchanged => {}
                    Ok(evaluated) => {
                        if let Some(shared) = running.get_mut(&key) {
                            shared.latest = evaluated.snapshot;
                        }
                        previous = evaluated.rows;
                        let frames = if settled { evaluated.frames } else { evaluated.frames_unsettled };
                        if !frames.is_empty() {
                            let _ = sender.send(Arc::new(Ok(frames)));
                        }
                    }
                    Err(failure) => {
                        let _ = sender.send(Arc::new(Err(failure)));
                        running.remove(&key);
                        return;
                    }
                }
            }
            pending.clear();
            match commits.recv().await {
                Ok(commit) => {
                    pending.push(commit);
                    // Bound this batch even if another process keeps writing.
                    for _ in 0..commits.len() {
                        match commits.try_recv() {
                            Ok(commit) => pending.push(commit),
                            Err(broadcast::error::TryRecvError::Lagged(_)) => {
                                commits = commits.resubscribe();
                                previous = None;
                                pending.clear();
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                }
                // Missed commits: read the query whole and send a snapshot.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    commits = commits.resubscribe();
                    previous = None;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }
}
