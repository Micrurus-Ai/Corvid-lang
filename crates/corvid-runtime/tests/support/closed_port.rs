//! A port that refuses every connection for as long as the test runs.

/// A port of this machine that is taken and not listened on. Asking the
/// system for a free port and giving it back is not the same: another test
/// of the file may be given it for its own server, and answers.
pub fn closed_port() -> u16 {
    let taken = tokio::net::TcpSocket::new_v4().unwrap();
    taken.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = taken.local_addr().unwrap().port();
    // Held until the tests end.
    std::mem::forget(taken);
    port
}
