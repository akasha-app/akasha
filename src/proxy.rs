use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream, UnixListener, lookup_host};
use tokio::task::JoinSet;

const LONGEST_HEAD: usize = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(30);
/// How long an address has to answer before the next one is tried beside it.
const HEAD_START: Duration = Duration::from_millis(250);
/// How many refused hosts are remembered: the agent chooses the names.
const REMEMBERED: usize = 100;

/// The hosts that may be reached. Neither confinement can tell hosts apart,
/// so the only way out is this proxy, which does.
#[derive(Clone, Debug)]
pub struct Hosts(Arc<BTreeSet<(String, u16)>>);

impl Hosts {
    /// Each as `name`, which means its port for HTTPS, or `name:port`.
    /// `None` when one of them is neither.
    pub fn new(hosts: &[String]) -> Option<Self> {
        let parsed: Option<BTreeSet<_>> = hosts.iter().map(|host| target(host, 443)).collect();
        parsed.map(|hosts| Self(Arc::new(hosts)))
    }

    fn allow(&self, target: &(String, u16)) -> bool {
        self.0.contains(target)
    }
}

/// The name and port of `name[:port]`.
fn target(text: &str, default: u16) -> Option<(String, u16)> {
    let (name, port) = match text.rsplit_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (text, default),
    };
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_');
    (!name.is_empty() && name.bytes().all(plain)).then_some((name, port))
}

/// The proxy of one run. It ends with the runtime it was started in, so
/// what a dead run leaves behind reaches nothing.
#[derive(Clone)]
pub struct Proxy {
    hosts: Hosts,
    refused: Arc<Mutex<BTreeSet<String>>>,
}

impl Proxy {
    pub fn new(hosts: Hosts) -> Self {
        Self {
            hosts,
            refused: Arc::default(),
        }
    }

    /// The hosts that were asked for and refused since this was last asked.
    pub fn take_refused(&self) -> Vec<String> {
        let refused = std::mem::take(&mut *self.refused.lock().unwrap());
        refused.into_iter().collect()
    }

    /// Listens on a port of this machine that the system chooses.
    pub async fn listen(&self) -> std::io::Result<u16> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let proxy = self.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(proxy.clone().serve(stream));
                }
            }
        });
        Ok(port)
    }

    /// Listens on a socket file, for an agent without this machine's network.
    pub fn listen_at(&self, path: &Path) -> std::io::Result<()> {
        let listener = UnixListener::bind(path)?;
        let proxy = self.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(proxy.clone().serve(stream));
                }
            }
        });
        Ok(())
    }

    async fn serve(self, mut client: impl AsyncRead + AsyncWrite + Unpin) {
        let head = tokio::time::timeout(PATIENCE, read_head(&mut client)).await;
        let Ok(Some((head, rest))) = head else {
            return;
        };
        let refusal = match Request::parse(&head) {
            None => "400 Bad Request",
            Some(request) if !self.hosts.allow(&request.target) => {
                let mut refused = self.refused.lock().unwrap();
                if refused.len() < REMEMBERED {
                    refused.insert(format!("{}:{}", request.target.0, request.target.1));
                }
                "403 Forbidden"
            }
            Some(request) => {
                let target = (request.target.0.as_str(), request.target.1);
                match tokio::time::timeout(PATIENCE, connected(target)).await {
                    Ok(Some(server)) => {
                        let _ = request.pass(client, server, &rest).await;
                        return;
                    }
                    _ => "502 Bad Gateway",
                }
            }
        };
        let answer =
            format!("HTTP/1.1 {refusal}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = client.write_all(answer.as_bytes()).await;
        let _ = client.shutdown().await;
    }
}

/// The request line and headers, and what came after them.
async fn read_head(client: &mut (impl AsyncRead + Unpin)) -> Option<(String, Vec<u8>)> {
    let mut got = Vec::new();
    loop {
        if let Some(end) = got.windows(4).position(|four| four == b"\r\n\r\n") {
            let rest = got.split_off(end + 4);
            return Some((String::from_utf8(got).ok()?, rest));
        }
        if got.len() > LONGEST_HEAD || client.read_buf(&mut got).await.ok()? == 0 {
            return None;
        }
    }
}

struct Request {
    target: (String, u16),
    /// What to send on in place of the head, for a request without a tunnel.
    head: Option<String>,
}

impl Request {
    fn parse(head: &str) -> Option<Self> {
        let (line, headers) = head.split_once("\r\n")?;
        let mut words = line.split(' ');
        let (method, at, version) = (words.next()?, words.next()?, words.next()?);
        if words.next().is_some() {
            return None;
        }
        if method == "CONNECT" {
            let (_, port) = at.rsplit_once(':')?;
            port.parse::<u16>().ok()?;
            return Some(Self {
                target: target(at, 443)?,
                head: None,
            });
        }
        let at = at.strip_prefix("http://")?;
        let (host, path) = at.split_at(at.find('/').unwrap_or(at.len()));
        let path = if path.is_empty() { "/" } else { path };
        // One request for each connection: the next one could name another
        // host, and only the first is looked at.
        let mut sent = format!("{method} {path} {version}\r\n");
        for header in headers.split("\r\n").filter(|header| !header.is_empty()) {
            let name = header.split(':').next()?.to_ascii_lowercase();
            if !matches!(
                name.as_str(),
                "connection" | "proxy-connection" | "keep-alive" | "proxy-authorization"
            ) {
                sent.push_str(header);
                sent.push_str("\r\n");
            }
        }
        sent.push_str("Connection: close\r\n\r\n");
        Some(Self {
            target: target(host, 80)?,
            head: Some(sent),
        })
    }

    async fn pass(
        &self,
        mut client: impl AsyncRead + AsyncWrite + Unpin,
        mut server: TcpStream,
        rest: &[u8],
    ) -> std::io::Result<()> {
        match &self.head {
            Some(head) => server.write_all(head.as_bytes()).await?,
            None => client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?,
        }
        server.write_all(rest).await?;
        copy_bidirectional(&mut client, &mut server).await?;
        Ok(())
    }
}

async fn connected(target: (&str, u16)) -> Option<TcpStream> {
    let addresses = lookup_host(target).await.ok()?;
    first(addresses.collect(), TcpStream::connect).await
}

/// The connection that is there first. An address is not waited for alone, as
/// `TcpStream::connect` does with several: where IPv6 leads nowhere, the first
/// one takes all the time there is.
async fn first<S, F>(addresses: Vec<SocketAddr>, connect: impl Fn(SocketAddr) -> F) -> Option<S>
where
    S: Send + 'static,
    F: Future<Output = std::io::Result<S>> + Send + 'static,
{
    let mut addresses = addresses.into_iter();
    let mut tries = JoinSet::new();
    loop {
        match addresses.next() {
            Some(address) => _ = tries.spawn(connect(address)),
            None if tries.is_empty() => return None,
            None => {}
        }
        tokio::select! {
            Some(tried) = tries.join_next() => {
                if let Ok(Ok(stream)) = tried {
                    return Some(stream);
                }
            }
            () = tokio::time::sleep(HEAD_START), if addresses.len() > 0 => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Connects to addresses by what their ports stand for, and returns the
    /// port of the one it got.
    async fn first_of(ports: &[u16]) -> Option<u16> {
        let addresses = ports.iter().map(|&port| (Ipv4Addr::LOCALHOST, port).into());
        let connect = |address: SocketAddr| async move {
            match address.port() {
                SILENT => std::future::pending().await,
                REFUSES => return Err(std::io::ErrorKind::ConnectionRefused.into()),
                SLOW => {
                    tokio::time::sleep(HEAD_START * 3).await;
                }
                _ => {}
            }
            Ok(address.port())
        };
        let found = first(addresses.collect(), connect);
        let limit = Duration::from_secs(5);
        let found = tokio::time::timeout(limit, found).await;
        found.expect("it waits for an address that does not answer")
    }

    const SILENT: u16 = 1;
    const REFUSES: u16 = 2;
    const SLOW: u16 = 3;
    const ANSWERS: u16 = 4;

    #[tokio::test]
    async fn an_address_that_does_not_answer_holds_up_no_other() {
        assert_eq!(first_of(&[SILENT, SILENT, ANSWERS]).await, Some(ANSWERS));
        assert_eq!(
            first_of(&[SLOW, SILENT]).await,
            Some(SLOW),
            "it is not given up"
        );
        assert_eq!(first_of(&[SILENT, REFUSES, ANSWERS]).await, Some(ANSWERS));
    }

    #[tokio::test]
    async fn the_first_address_is_taken_where_it_answers_and_none_where_all_refuse() {
        assert_eq!(first_of(&[ANSWERS, 5]).await, Some(ANSWERS));
        assert_eq!(first_of(&[REFUSES, REFUSES]).await, None);
        assert_eq!(first_of(&[]).await, None);
    }

    #[test]
    fn hosts_are_named_with_or_without_a_port() {
        let hosts = Hosts::new(&["api.example.com".into(), "Model.Test:8080".into()]).unwrap();
        let allows = |name: &str, port| hosts.allow(&(name.into(), port));
        assert!(allows("api.example.com", 443));
        assert!(allows("model.test", 8080));
        assert!(!allows("api.example.com", 80));
        assert!(!allows("example.com", 443));
        assert!(!allows("x.api.example.com", 443));
        for wrong in ["", "https://api.example.com", "a b", "name:port", "*"] {
            assert!(Hosts::new(&[wrong.into()]).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_tunnel_goes_to_the_host_it_names() {
        let request = Request::parse("CONNECT API.example.com.:443 HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!(request.target, ("api.example.com".into(), 443));
        assert!(Request::parse("CONNECT api.example.com HTTP/1.1\r\n\r\n").is_none());
        assert!(Request::parse("GET /path HTTP/1.1\r\n\r\n").is_none());
        assert!(Request::parse("GET https://example.com/ HTTP/1.1\r\n\r\n").is_none());
    }

    #[test]
    fn the_host_is_the_one_connected_to_and_not_the_one_a_header_claims() {
        let request = Request::parse(
            "GET http://evil.test/x?y HTTP/1.1\r\nHost: model.test\r\nProxy-Connection: keep-alive\r\n\r\n",
        )
        .unwrap();
        assert_eq!(request.target, ("evil.test".into(), 80));
        assert_eq!(
            request.head.unwrap(),
            "GET /x?y HTTP/1.1\r\nHost: model.test\r\nConnection: close\r\n\r\n"
        );
        let user = Request::parse("GET http://model.test@evil.test/ HTTP/1.1\r\n\r\n");
        assert!(user.is_none());
    }

    async fn ask(port: u16, request: String) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    }

    #[tokio::test]
    async fn what_is_allowed_is_passed_on_and_the_rest_is_refused_and_noted() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let there = server.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = server.accept().await {
                let mut got = [0; 1024];
                let count = stream.read(&mut got).await.unwrap();
                stream.write_all(b"GOT ").await.unwrap();
                stream.write_all(&got[..count]).await.unwrap();
            }
        });
        let proxy = Proxy::new(Hosts::new(&[format!("localhost:{there}")]).unwrap());
        let port = proxy.listen().await.unwrap();

        let plain = ask(
            port,
            format!("GET http://localhost:{there}/a HTTP/1.1\r\n\r\n"),
        )
        .await;
        assert!(plain.starts_with("GOT GET /a HTTP/1.1"), "{plain}");
        let tunnel = format!("CONNECT localhost:{there} HTTP/1.1\r\n\r\nhello");
        let tunnel = ask(port, tunnel).await;
        assert_eq!(tunnel, "HTTP/1.1 200 OK\r\n\r\nGOT hello");
        assert_eq!(proxy.take_refused(), Vec::<String>::new());

        let other = ask(port, format!("CONNECT 127.0.0.1:{there} HTTP/1.1\r\n\r\n")).await;
        assert!(other.starts_with("HTTP/1.1 403"), "{other}");
        assert_eq!(proxy.take_refused(), [format!("127.0.0.1:{there}")]);
        assert!(proxy.take_refused().is_empty());
    }
}
