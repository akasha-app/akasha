use crate::config::Web;
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicU16, Ordering};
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

/// Where Gate is called on the page of the person.
pub const MCP: &str = "/mcp";

/// What of a request for Gate is passed on. Anything else could tell Gate who
/// asks, or have the connection go on as another one.
const PASSED: [&str; 6] = [
    "accept",
    "content-length",
    "content-type",
    "expect",
    "transfer-encoding",
    "user-agent",
];
/// As the headers of the protocol begin.
const PROTOCOL: &str = "mcp-";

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
    desk: Desk,
    /// The port the agent knows this by.
    known_as: Arc<AtomicU16>,
    /// The token of the run, for what goes to Gate.
    token: Arc<Mutex<Option<String>>>,
}

/// The page of the person, which no host the agent may reach leads to.
#[derive(Clone, Debug)]
pub struct Desk {
    port: u16,
    published: Option<(String, u16)>,
}

impl Desk {
    pub fn of(web: &Web) -> Self {
        let published = web.link.as_deref().and_then(|link| {
            let (_, host) = link.trim_end_matches('/').split_once("://")?;
            target(host, 443)
        });
        Self {
            port: web.port,
            published,
        }
    }

    fn is_at(&self, address: &SocketAddr) -> bool {
        let ip = address.ip().to_canonical();
        address.port() == self.port && (ip.is_loopback() || ip.is_unspecified())
    }
}

impl Proxy {
    pub fn new(hosts: Hosts, desk: Desk) -> Self {
        Self {
            hosts,
            refused: Arc::default(),
            desk,
            known_as: Arc::default(),
            token: Arc::default(),
        }
    }

    /// Has the proxy take what the agent sends to this port of its own
    /// computer for something meant for the proxy itself.
    pub(crate) fn is_known_as(&self, port: u16) {
        self.known_as.store(port, Ordering::Relaxed);
    }

    /// Leads what is meant for Gate there as the run with this token, or
    /// nowhere without one.
    pub fn lead_as(&self, token: Option<String>) {
        *self.token.lock().unwrap() = token;
    }

    /// Whether the agent means the proxy itself.
    fn is_self(&self, (name, port): &(String, u16)) -> bool {
        *port == self.known_as.load(Ordering::Relaxed)
            && matches!(name.as_str(), "127.0.0.1" | "localhost")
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

    /// The head to send to Gate for a request to the proxy itself, or why
    /// there is none.
    fn for_gate(&self, head: &str) -> Result<String, &'static str> {
        const WRONG: &str = "400 Bad Request";
        let (line, headers) = head.split_once("\r\n").ok_or(WRONG)?;
        let words: Vec<&str> = line.split(' ').collect();
        let [method, at, "HTTP/1.1"] = words[..] else {
            return Err(WRONG);
        };
        let path = match at.strip_prefix("http://") {
            Some(at) => at.find('/').map_or("/", |from| &at[from..]),
            None => at,
        };
        if path != MCP {
            return Err("404 Not Found");
        }
        if !method.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(WRONG);
        }
        let mut sent = format!("{method} {MCP} HTTP/1.1\r\n");
        let mut lengths = 0;
        for header in headers.split("\r\n").filter(|header| !header.is_empty()) {
            let (name, value) = header.split_once(':').ok_or(WRONG)?;
            let name = name.to_ascii_lowercase();
            // What the two sides could read differently would be a second
            // request to one of them.
            if !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                || value.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0))
            {
                return Err(WRONG);
            }
            if matches!(name.as_str(), "content-length" | "transfer-encoding") {
                lengths += 1;
            }
            if PASSED.contains(&name.as_str()) || name.starts_with(PROTOCOL) {
                sent.push_str(&format!("{name}:{value}\r\n"));
            }
        }
        if lengths > 1 {
            return Err(WRONG);
        }
        let token = self.token.lock().unwrap().clone();
        let token = token.ok_or("503 Service Unavailable")?;
        let desk = self.desk.port;
        sent.push_str(&format!(
            "host: 127.0.0.1:{desk}\r\nauthorization: Bearer {token}\r\nconnection: close\r\n\r\n"
        ));
        Ok(sent)
    }

    /// Where a request to the proxy itself goes, and with what head.
    async fn to_gate(&self, head: &str) -> Result<(TcpStream, Option<String>), &'static str> {
        let head = self.for_gate(head)?;
        let desk = (Ipv4Addr::LOCALHOST, self.desk.port);
        match TcpStream::connect(desk).await {
            Ok(server) => Ok((server, Some(head))),
            Err(_) => Err("502 Bad Gateway"),
        }
    }

    async fn to_host(
        &self,
        Request { target, head }: Request,
    ) -> Result<(TcpStream, Option<String>), &'static str> {
        if !self.hosts.allow(&target) || self.desk.published.as_ref() == Some(&target) {
            let mut refused = self.refused.lock().unwrap();
            if refused.len() < REMEMBERED {
                refused.insert(format!("{}:{}", target.0, target.1));
            }
            return Err("403 Forbidden");
        }
        let server = connected((&target.0, target.1), &self.desk);
        match tokio::time::timeout(PATIENCE, server).await {
            Ok(Some(server)) => Ok((server, head)),
            _ => Err("502 Bad Gateway"),
        }
    }

    async fn serve(self, mut client: impl AsyncRead + AsyncWrite + Unpin) {
        let read = tokio::time::timeout(PATIENCE, read_head(&mut client, Vec::new())).await;
        let Ok(Some((head, mut rest))) = read else {
            return;
        };
        let led = match Request::parse(&head) {
            Some(request) if !self.is_self(&request.target) => self.to_host(request).await,
            // Some clients make a tunnel to every address there is.
            Some(Request { head: None, .. }) => {
                if client.write_all(TUNNEL).await.is_err() {
                    return;
                }
                let read = tokio::time::timeout(PATIENCE, read_head(&mut client, rest)).await;
                let Ok(Some((head, after))) = read else {
                    return;
                };
                rest = after;
                self.to_gate(&head).await
            }
            _ => self.to_gate(&head).await,
        };
        let refusal = match led {
            Ok((mut server, head)) => {
                let begun = match head {
                    Some(head) => server.write_all(head.as_bytes()).await,
                    None => client.write_all(TUNNEL).await,
                };
                if begun.is_ok() && server.write_all(&rest).await.is_ok() {
                    let _ = copy_bidirectional(&mut client, &mut server).await;
                }
                return;
            }
            Err(refusal) => refusal,
        };
        let answer =
            format!("HTTP/1.1 {refusal}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = client.write_all(answer.as_bytes()).await;
        let _ = client.shutdown().await;
        // What is left unread as the connection closes takes the answer with
        // it, before whoever still writes has read it.
        let mut nowhere = tokio::io::sink();
        let left = tokio::io::copy(&mut client, &mut nowhere);
        let _ = tokio::time::timeout(PATIENCE, left).await;
    }
}

/// What a tunnel begins with.
const TUNNEL: &[u8] = b"HTTP/1.1 200 OK\r\n\r\n";

/// The request line and headers, and what came after them. `got` came before.
async fn read_head(
    client: &mut (impl AsyncRead + Unpin),
    mut got: Vec<u8>,
) -> Option<(String, Vec<u8>)> {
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
}

async fn connected(target: (&str, u16), desk: &Desk) -> Option<TcpStream> {
    let addresses = lookup_host(target).await.ok()?;
    let addresses = addresses.filter(|address| !desk.is_at(address));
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
        let hosts = Hosts::new(&[format!("localhost:{there}")]).unwrap();
        let proxy = Proxy::new(hosts, Desk::of(&Web::default()));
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

    /// A proxy known by its own port, before a Desk that answers with what
    /// reached it.
    async fn before_a_desk(hosts: &[String]) -> (Proxy, u16, u16) {
        let desk = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let there = desk.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = desk.accept().await {
                let mut got = Vec::new();
                while !got.ends_with(b"{}") {
                    assert!(stream.read_buf(&mut got).await.unwrap() > 0);
                }
                stream.write_all(&got).await.unwrap();
            }
        });
        let web = Web {
            port: there,
            link: Some("https://desk.example.ts.net/".into()),
        };
        let proxy = Proxy::new(Hosts::new(hosts).unwrap(), Desk::of(&web));
        let port = proxy.listen().await.unwrap();
        proxy.is_known_as(port);
        (proxy, port, there)
    }

    #[tokio::test]
    async fn what_is_meant_for_gate_goes_there_as_the_run_and_as_nobody_else() {
        let (proxy, port, desk) = before_a_desk(&[]).await;
        proxy.lead_as(Some("ours".into()));
        let headers = "Host: localhost\r\nOrigin: http://localhost\r\nAuthorization: Bearer theirs\r\nX-Forwarded-Host: a\r\nCookie: a=b\r\nConnection: keep-alive, Upgrade\r\nUpgrade: h2c\r\nAccept: text/event-stream\r\nMcp-Method: tools/call\r\nContent-Length: 2\r\n\r\n{}";
        let expected = format!(
            "POST /mcp HTTP/1.1\r\naccept: text/event-stream\r\nmcp-method: tools/call\r\ncontent-length: 2\r\nhost: 127.0.0.1:{desk}\r\nauthorization: Bearer ours\r\nconnection: close\r\n\r\n{{}}"
        );
        for at in [
            "/mcp".to_owned(),
            format!("http://127.0.0.1:{port}/mcp"),
            format!("http://localhost:{port}/mcp"),
        ] {
            let got = ask(port, format!("POST {at} HTTP/1.1\r\n{headers}")).await;
            assert_eq!(got, expected, "{at}");
        }
        let tunnel =
            format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\nPOST /mcp HTTP/1.1\r\n{headers}");
        let got = ask(port, tunnel).await;
        assert_eq!(got, format!("HTTP/1.1 200 OK\r\n\r\n{expected}"));
    }

    #[tokio::test]
    async fn no_other_path_of_the_desk_is_reached_and_none_without_a_token() {
        let (proxy, port, _) = before_a_desk(&[]).await;
        let status = async |request: String| ask(port, request).await[9..12].to_owned();
        let post = |at: &str| format!("POST {at} HTTP/1.1\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(status(post("/mcp")).await, "503");
        proxy.lead_as(Some("ours".into()));
        for at in [
            "/",
            "/login",
            "/settings",
            "/gate/keys/x",
            "/mcp/",
            "/mcp?a",
            "/mcp/../login",
            "//mcp",
            "/%6dcp",
            &format!("http://127.0.0.1:{port}/login"),
            &format!("http://127.0.0.1:{port}"),
        ] {
            assert_eq!(status(post(at)).await, "404", "{at}");
        }
        for wrong in [
            "POST /mcp HTTP/1.0\r\n\r\n",
            "POST /mcp  HTTP/1.1\r\n\r\n",
            "POST /mcp HTTP/1.1\r\nAccept: a\nX: b\r\n\r\n",
            "POST /mcp HTTP/1.1\r\nAccept : a\r\n\r\n",
            "POST /mcp HTTP/1.1\r\n folded\r\n\r\n",
            "POST /mcp HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n",
            "POST /mcp HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ] {
            assert_eq!(status(wrong.into()).await, "400", "{wrong:?}");
        }
        proxy.lead_as(None);
        assert_eq!(status(post("/mcp")).await, "503");
    }

    #[tokio::test]
    async fn the_desk_is_closed_also_where_its_host_may_be_reached() {
        let through = async |port, to: &str| {
            let tunnel = format!("CONNECT {to} HTTP/1.1\r\n\r\nhello");
            ask(port, tunnel).await[9..12].to_owned()
        };
        let (_, port, desk) = before_a_desk(&["desk.example.ts.net".into()]).await;
        assert_eq!(through(port, "desk.example.ts.net:443").await, "403");
        let open: Vec<String> = ["localhost", "127.0.0.1", "0.0.0.0"]
            .iter()
            .map(|name| format!("{name}:{desk}"))
            .collect();
        let web = Web {
            port: desk,
            link: None,
        };
        let proxy = Proxy::new(Hosts::new(&open).unwrap(), Desk::of(&web));
        let port = proxy.listen().await.unwrap();
        for to in &open {
            assert_eq!(through(port, to).await, "502", "{to}");
        }
    }
}
