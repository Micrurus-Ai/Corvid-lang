/// How long this server lets a client take to send its request
/// (`docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md`),
/// by the bounds both Corvid servers keep (`corvid_driver::request_limits`).
///
/// A connection's input goes through [`PacedConnection`], which keeps two
/// clocks while none of the connection's requests is in flight: the idle
/// wait for a request's first byte, and the head that follows it. A request
/// is in flight from the moment it reaches the server's service, which is
/// also the moment its head has been read, until its answer's body has
/// been sent or dropped, so a streamed answer that pauses is never cut. A
/// request's body is held to a longest wait and a floor on its speed by
/// [`bound_body`]; one that breaks either is answered `408`.
mod read_bounds {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::task::{Context, Poll};
    use std::time::Duration;

    use axum::body::{Body, Bytes};
    use axum::http::{HeaderValue, Request, Response, StatusCode};
    use axum::middleware::Next;
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::TcpStream;
    use tokio::time::{Instant, Sleep};

    const HEAD_READ_SECS: u64 = __HEAD_READ_SECS__;
    const KEPT_ALIVE_IDLE_SECS: u64 = __KEPT_ALIVE_IDLE_SECS__;
    const BODY_WAIT_SECS: u64 = __BODY_WAIT_SECS__;
    const BODY_FLOOR_BYTES_PER_SEC: u64 = __BODY_FLOOR_BYTES_PER_SEC__;
    pub(crate) const BODY_TOO_SLOW_ERROR: &str = __BODY_TOO_SLOW_ERROR__;
    pub(crate) const BODY_TOO_SLOW_DETAIL: &str = __BODY_TOO_SLOW_DETAIL__;

    /// Whether `error`, from reading a body, is the body arriving too
    /// slowly.
    pub(crate) fn too_slow(error: &axum::Error) -> bool {
        error.to_string() == BODY_TOO_SLOW_DETAIL
    }
    pub(crate) const TEST_READ_LIMIT_ENV: &str = __TEST_READ_LIMIT_ENV__;

    /// One of the bounds' seconds: a second, or, in a server built for
    /// tests, the milliseconds its test switch gives.
    fn unit() -> Duration {
        static UNIT: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
        *UNIT.get_or_init(|| {
            let shortened = std::env::var(TEST_READ_LIMIT_ENV).ok().filter(|_| crate::BUILT_FOR_TESTS).and_then(|ms| ms.trim().parse::<u64>().ok());
            shortened.map_or(Duration::from_secs(1), Duration::from_millis)
        })
    }

    fn seconds(count: u64) -> Duration {
        unit() * count as u32
    }

    /// Whether the test switch is set where it is not read: a server not
    /// built for tests refuses to start with it.
    pub(crate) fn switch_set_outside_tests() -> bool {
        !crate::BUILT_FOR_TESTS && std::env::var(TEST_READ_LIMIT_ENV).is_ok_and(|value| !value.trim().is_empty())
    }

    /// How many of one connection's requests are in flight, and the
    /// connection's reader to wake when the last one ends, so its idle
    /// clock starts then and not at its next byte.
    #[derive(Clone, Default)]
    pub(crate) struct InFlight(Arc<AtomicUsize>, Arc<std::sync::Mutex<Option<std::task::Waker>>>);

    impl InFlight {
        fn busy(&self) -> bool {
            self.0.load(Ordering::Acquire) > 0
        }

        /// Wake the reader when the last request in flight ends.
        fn wake_when_idle(&self, cx: &Context<'_>) {
            *self.1.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(cx.waker().clone());
        }

        fn ended(&self) {
            if self.0.fetch_sub(1, Ordering::AcqRel) == 1 {
                if let Some(waker) = self.1.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
                    waker.wake();
                }
            }
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Wait {
        /// No request is in flight and none has begun: waiting for a first
        /// byte.
        Idle,
        /// A request's first byte has arrived and the request has not yet
        /// reached the service: its head is being read.
        Head,
        /// A request is in flight: nothing is timed here.
        Busy,
    }

    /// A connection's input, closed when a client keeps it idle too long or
    /// sends a head too slowly.
    pub(crate) struct PacedConnection {
        stream: TcpStream,
        in_flight: InFlight,
        wait: Wait,
        clock: Pin<Box<Sleep>>,
    }

    impl PacedConnection {
        pub(crate) fn new(stream: TcpStream, in_flight: InFlight) -> Self {
            // A new connection that sends nothing has the head's time.
            let clock = Box::pin(tokio::time::sleep(seconds(HEAD_READ_SECS)));
            Self { stream, in_flight, wait: Wait::Idle, clock }
        }

        fn start(&mut self, wait: Wait, secs: u64) {
            self.wait = wait;
            self.clock.as_mut().reset(Instant::now() + seconds(secs));
        }
    }

    impl AsyncRead for PacedConnection {
        fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
            if self.in_flight.busy() {
                self.wait = Wait::Busy;
                self.in_flight.wake_when_idle(cx);
            } else if self.wait == Wait::Busy {
                // The last answer is done: the connection waits for its next
                // request, longer than a load balancer keeps it.
                self.start(Wait::Idle, KEPT_ALIVE_IDLE_SECS);
            }
            let before = buf.filled().len();
            let this = &mut *self;
            let read = Pin::new(&mut this.stream).poll_read(cx, buf);
            if let Poll::Ready(Ok(())) = &read {
                if buf.filled().len() > before && self.wait == Wait::Idle {
                    self.start(Wait::Head, HEAD_READ_SECS);
                }
                return read;
            }
            if read.is_pending() && self.wait != Wait::Busy && self.clock.as_mut().poll(cx).is_ready() {
                let waited = if self.wait == Wait::Head { "its request's head arrived too slowly" } else { "it stayed idle too long" };
                return Poll::Ready(Err(std::io::Error::new(std::io::ErrorKind::TimedOut, format!("a connection was closed: {waited}"))));
            }
            read
        }
    }

    impl AsyncWrite for PacedConnection {
        fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut self.stream).poll_write(cx, data)
        }

        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.stream).poll_flush(cx)
        }

        fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.stream).poll_shutdown(cx)
        }

        fn poll_write_vectored(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bufs: &[std::io::IoSlice<'_>]) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut self.stream).poll_write_vectored(cx, bufs)
        }

        fn is_write_vectored(&self) -> bool {
            self.stream.is_write_vectored()
        }
    }

    /// An answer's body, counted in flight until it has been sent or
    /// dropped.
    pub(crate) struct Counted {
        body: Body,
        in_flight: InFlight,
    }

    impl Counted {
        /// Count a request in flight on `in_flight` from now.
        pub(crate) fn begin(in_flight: &InFlight) {
            in_flight.0.fetch_add(1, Ordering::AcqRel);
        }

        pub(crate) fn new(body: Body, in_flight: InFlight) -> Self {
            Self { body, in_flight }
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            self.in_flight.ended();
        }
    }

    impl http_body::Body for Counted {
        type Data = Bytes;
        type Error = axum::Error;

        fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<http_body::Frame<Bytes>, axum::Error>>> {
            Pin::new(&mut self.body).poll_frame(cx)
        }

        fn is_end_stream(&self) -> bool {
            self.body.is_end_stream()
        }

        fn size_hint(&self) -> http_body::SizeHint {
            self.body.size_hint()
        }
    }

    /// A request's body, held to a longest wait for more bytes and, after
    /// its first wait, to a floor on its average speed.
    struct PacedBody {
        body: Body,
        clock: Pin<Box<Sleep>>,
        started: Instant,
        last: Instant,
        bytes: u64,
        too_slow: Arc<AtomicBool>,
    }

    impl PacedBody {
        /// When the body breaks a bound if nothing more arrives: its next
        /// wait's end, or the moment its average falls below the floor.
        fn deadline(&self) -> Instant {
            let wait = self.last + seconds(BODY_WAIT_SECS);
            let floor_secs = (self.bytes / BODY_FLOOR_BYTES_PER_SEC).max(BODY_WAIT_SECS);
            wait.min(self.started + seconds(floor_secs))
        }
    }

    impl http_body::Body for PacedBody {
        type Data = Bytes;
        type Error = axum::Error;

        fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<http_body::Frame<Bytes>, axum::Error>>> {
            let frame = Pin::new(&mut self.body).poll_frame(cx);
            if let Poll::Ready(Some(Ok(frame))) = &frame {
                if let Some(data) = frame.data_ref() {
                    self.bytes += data.len() as u64;
                    self.last = Instant::now();
                    let deadline = self.deadline();
                    self.clock.as_mut().reset(deadline);
                    // A body that arrives, but behind the floor, is cut as it
                    // arrives.
                    if Instant::now() >= deadline {
                        self.too_slow.store(true, Ordering::Release);
                        return Poll::Ready(Some(Err(axum::Error::new(BODY_TOO_SLOW_DETAIL))));
                    }
                }
            }
            if frame.is_pending() && self.clock.as_mut().poll(cx).is_ready() {
                self.too_slow.store(true, Ordering::Release);
                return Poll::Ready(Some(Err(axum::Error::new(BODY_TOO_SLOW_DETAIL))));
            }
            frame
        }

        fn is_end_stream(&self) -> bool {
            self.body.is_end_stream()
        }

        fn size_hint(&self) -> http_body::SizeHint {
            self.body.size_hint()
        }
    }

    /// Hold every request's body to the two bounds. A body that breaks one
    /// is answered `408` in the one shape of a failure, whatever the route
    /// made of the part it read, and the connection is closed.
    pub(crate) async fn bound_body(request: Request<Body>, next: Next) -> axum::response::Response {
        let too_slow = Arc::new(AtomicBool::new(false));
        let now = Instant::now();
        let (parts, body) = request.into_parts();
        let clock = Box::pin(tokio::time::sleep_until(now + seconds(BODY_WAIT_SECS)));
        let paced = PacedBody { body, clock, started: now, last: now, bytes: 0, too_slow: too_slow.clone() };
        let response = next.run(Request::from_parts(parts, Body::new(paced))).await;
        // A handler that read the body answered the `408` itself, and its
        // record says so; any other answer to a body cut short is replaced.
        if !too_slow.load(Ordering::Acquire) || response.status() == StatusCode::REQUEST_TIMEOUT {
            return response;
        }
        say!("corvid server: a request's body arrived too slowly to be read, and was answered 408");
        let mut late = Response::new(Body::from(crate::failure_body(BODY_TOO_SLOW_ERROR, BODY_TOO_SLOW_DETAIL)));
        *late.status_mut() = StatusCode::REQUEST_TIMEOUT;
        late.headers_mut().insert(axum::http::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
        late.headers_mut().insert(axum::http::header::CONNECTION, HeaderValue::from_static("close"));
        late
    }

    /// Serve `app` on `listener` until `stop` resolves, each connection
    /// through [`PacedConnection`], then let the requests in flight finish.
    pub(crate) async fn serve(listener: tokio::net::TcpListener, app: axum::Router, stop: impl Future<Output = ()>) -> std::io::Result<()> {
        use hyper_util::rt::{TokioExecutor, TokioIo};
        use tower_service::Service;
        let builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
        let graceful = hyper_util::server::graceful::GracefulShutdown::new();
        tokio::pin!(stop);
        loop {
            let (stream, _) = tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok(accepted) => accepted,
                    // A connection that failed as it was accepted (too many
                    // open files, a reset) is let go; the server goes on.
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                        continue;
                    }
                },
                _ = &mut stop => break,
            };
            let _ = stream.set_nodelay(true);
            let in_flight = InFlight::default();
            let io = TokioIo::new(PacedConnection::new(stream, in_flight.clone()));
            let app = app.clone();
            let service = hyper::service::service_fn(move |request: Request<hyper::body::Incoming>| {
                let mut app = app.clone();
                let in_flight = in_flight.clone();
                Counted::begin(&in_flight);
                async move {
                    let response = app.call(request.map(Body::new)).await;
                    response.map(|response| response.map(|body| Body::new(Counted::new(body, in_flight))))
                }
            });
            let connection = builder.serve_connection_with_upgrades(io, service).into_owned();
            let connection = graceful.watch(connection);
            tokio::spawn(async move {
                let _ = connection.await;
            });
        }
        drop(listener);
        graceful.shutdown().await;
        Ok(())
    }
}
