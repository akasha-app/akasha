//! One HTTP/1.1 POST to the prefiltering server, a connection each. A crate for
//! a client would bring TLS and pools that a server on this computer does not
//! need.

use super::Endpoint;
use crate::error::{Error, Result};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// The most of an answer that is read. One answer to one question is far
/// smaller.
const LIMIT: usize = 1 << 20;

/// The status and the body of the answer. Nothing waits longer than
/// `timeout` for the server, and the whole of it takes little more.
pub fn post(
    endpoint: &Endpoint,
    path: &str,
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, Vec<u8>)> {
    let deadline = Instant::now() + timeout;
    let unreachable = |_| Error::Prefilter("cannot be reached");
    match endpoint {
        Endpoint::Socket(socket) => {
            let stream = connect(socket, timeout).map_err(unreachable)?;
            stream
                .set_read_timeout(Some(timeout))
                .map_err(unreachable)?;
            exchange(stream, "localhost", path, body, deadline)
        }
        Endpoint::Loopback(address) => {
            let stream = TcpStream::connect_timeout(address, timeout).map_err(unreachable)?;
            stream
                .set_read_timeout(Some(timeout))
                .map_err(unreachable)?;
            stream
                .set_write_timeout(Some(timeout))
                .map_err(unreachable)?;
            exchange(stream, &address.to_string(), path, body, deadline)
        }
    }
}

/// Connects to the socket within `timeout`. `UnixStream::connect` takes no
/// timeout, and Linux waits without end for a server whose queue is full; it
/// waits only as long as the send timeout, which is set before connecting.
fn connect(socket: &Path, timeout: Duration) -> std::io::Result<UnixStream> {
    let bytes = socket.as_os_str().as_bytes();
    // SAFETY: an all-zero sockaddr_un is a valid, empty address.
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.len() >= address.sun_path.len() {
        return Err(ErrorKind::InvalidInput.into());
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (to, from) in address.sun_path.iter_mut().zip(bytes) {
        *to = *from as libc::c_char;
    }
    // SAFETY: socket(2) has no preconditions; a negative result is an error.
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `fd` was just opened and nothing else owns it.
    let stream = UnixStream::from(unsafe { OwnedFd::from_raw_fd(fd) });
    // macOS has no SOCK_CLOEXEC; the agent this process starts must not inherit it.
    // SAFETY: `fd` is open for as long as `stream` lives.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    stream.set_write_timeout(Some(timeout))?;
    let length = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    // SAFETY: `address` is a sockaddr_un of `length` bytes and `fd` is open.
    let connected =
        unsafe { libc::connect(fd, (&raw const address).cast::<libc::sockaddr>(), length) };
    if connected < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(stream)
}

fn exchange(
    mut stream: impl Read + Write,
    host: &str,
    path: &str,
    body: &[u8],
    deadline: Instant,
) -> Result<(u16, Vec<u8>)> {
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let sent = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body));
    sent.map_err(|_| Error::Prefilter("cannot be reached"))?;
    let mut got = Vec::new();
    let mut part = [0; 8192];
    loop {
        if let Some(answer) = answer(&got, false)? {
            return Ok(answer);
        }
        if got.len() > LIMIT {
            return Err(unreadable());
        }
        if Instant::now() > deadline {
            return Err(late());
        }
        match stream.read(&mut part) {
            Ok(0) => return answer(&got, true)?.ok_or_else(unreadable),
            Ok(n) => got.extend_from_slice(&part[..n]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return Err(late());
            }
            Err(_) => return Err(unreadable()),
        }
    }
}

fn late() -> Error {
    Error::Prefilter("did not answer in time")
}

fn unreadable() -> Error {
    Error::Prefilter("gave an answer that cannot be read")
}

/// The answer in what was read, once it is whole. `closed` says the server
/// will send no more, which ends a body that has no length.
fn answer(got: &[u8], closed: bool) -> Result<Option<(u16, Vec<u8>)>> {
    let Some(end) = got.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Ok(None);
    };
    let head = std::str::from_utf8(&got[..end]).map_err(|_| unreadable())?;
    let rest = &got[end + 4..];
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or_default();
    let status = match status.split(' ').collect::<Vec<_>>()[..] {
        [version, code, ..] if version.starts_with("HTTP/1.") => code.parse().ok(),
        _ => None,
    };
    let status = status.ok_or_else(unreadable)?;
    let mut chunked = false;
    let mut length = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or_else(unreadable)?;
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            "content-length" => length = Some(value.parse::<usize>().map_err(|_| unreadable())?),
            _ => {}
        }
    }
    let body = match (chunked, length) {
        (true, _) => dechunk(rest)?,
        (false, Some(length)) => rest.get(..length).map(<[u8]>::to_vec),
        (false, None) => closed.then(|| rest.to_vec()),
    };
    Ok(body.map(|body| (status, body)))
}

/// The body sent in chunks, once the last of them came.
fn dechunk(mut rest: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut body = Vec::new();
    loop {
        let Some(end) = rest.windows(2).position(|window| window == b"\r\n") else {
            return Ok(None);
        };
        let line = std::str::from_utf8(&rest[..end]).map_err(|_| unreadable())?;
        let size = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size, 16).map_err(|_| unreadable())?;
        if size == 0 {
            return Ok(Some(body));
        }
        if size > LIMIT {
            return Err(unreadable());
        }
        let start = end + 2;
        let Some(chunk) = rest.get(start..start + size + 2) else {
            return Ok(None);
        };
        body.extend_from_slice(&chunk[..size]);
        rest = &rest[start + size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(got: &str) -> Option<(u16, String)> {
        let answer = answer(got.as_bytes(), false).unwrap();
        answer.map(|(status, body)| (status, String::from_utf8(body).unwrap()))
    }

    #[test]
    fn a_chunk_longer_than_anything_that_can_be_read_is_unreadable() {
        let got = b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\nffffffffffffffff\r\nxx\r\n0\r\n\r\n";
        assert!(answer(got, false).is_err());
    }

    #[test]
    fn an_answer_is_whole_once_its_length_was_read() {
        let head = "HTTP/1.1 200 OK\r\ncontent-length: 3\r\n\r\n";
        assert_eq!(whole(&format!("{head}{{}}")), None);
        assert_eq!(whole(&format!("{head}{{ }}")), Some((200, "{ }".into())));
        assert_eq!(whole("HTTP/1.1 200 OK\r\nContent-Le"), None);
    }

    #[test]
    fn an_answer_in_chunks_is_whole_after_the_last_one() {
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        assert_eq!(whole(&format!("{head}2\r\n{{\"\r\n")), None);
        let body = format!("{head}2\r\n{{\"\r\nb;x=y\r\nanswers\":1}}\r\n0\r\n\r\n");
        assert_eq!(whole(&body), Some((200, "{\"answers\":1}".into())));
    }

    #[test]
    fn an_answer_without_a_length_ends_when_the_server_closes() {
        let got = b"HTTP/1.0 500 Internal Server Error\r\n\r\noops";
        assert_eq!(answer(got, false).unwrap(), None);
        assert_eq!(answer(got, true).unwrap(), Some((500, b"oops".to_vec())));
    }

    #[test]
    fn what_is_not_http_cannot_be_read() {
        assert!(answer(b"SSH-2.0-OpenSSH\r\n\r\n", true).is_err());
        let chunks = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n";
        assert!(answer(chunks, false).is_err());
    }
}
