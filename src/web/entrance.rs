//! The paths of Gate that are part of this site. Gate checks for itself who
//! comes there, and what passes is none of the page's business: neither what a
//! run calls, nor the keys of an account, nor what an AI proves itself with.

/// Whether whoever asks for this path wants Gate.
pub(super) fn leads_to_gate(path: &str) -> bool {
    path == "/mcp"
        || ["/gate/", "/oauth/", "/.well-known/oauth-"]
            .iter()
            .any(|under| path.starts_with(under))
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::outside::Connecting;
    use crate::outside::tests::Lab;
    use crate::proxy::{Desk, Hosts, Proxy};
    use akasha_gate::{Confirmed, GrantAnswer, NewAccount, Subject};
    use axum::body::Bytes;
    use http_body::Frame;
    use std::convert::Infallible;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll};

    const BACK: &str = "http://localhost:3118/callback";
    const VERIFIER: &str = "a-verifier-that-nobody-guesses-0123456789-abcdef";
    /// The digest of the verifier.
    const CHALLENGE: &str = "r5c162ClwYJQD9LwCjNLW5Som074GoDcm-9z_KU7a9I";

    fn between<'a>(text: &'a str, before: &str, after: &str) -> &'a str {
        let rest = text.split_once(before).expect("it is there").1;
        rest.split(after).next().unwrap()
    }

    /// The Desk's server beside a Gate that runs.
    struct Site {
        lab: Lab,
        port: u16,
        runtime: tokio::runtime::Runtime,
    }

    impl Site {
        fn open() -> Self {
            let mut lab = Lab::set_up();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let config = format!("models.secretary.kind = \"claude\"\nweb.port = {port}\n");
            std::fs::write(lab.places.config(), config).unwrap();
            lab.start();
            lab.until(None);
            let page = Arc::new(Page::new(&lab.outside, &lab.places, &lab.events));
            let runtime = tokio::runtime::Runtime::new().unwrap();
            listener.set_nonblocking(true).unwrap();
            let _within = runtime.enter();
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            runtime.spawn(async move { axum::serve(listener, app(page)).await });
            drop(_within);
            Self { lab, port, runtime }
        }

        /// The status and the whole answer.
        fn ask(&self, head: &str, body: &str) -> (u16, String) {
            let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
            let length = body.len();
            // In one piece: what comes after the answer cuts the connection, and the
            // answer is lost with it.
            let request = format!(
                "{head}\r\nHost: localhost:{}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}",
                self.port
            );
            stream.write_all(request.as_bytes()).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            (answer[9..12].parse().unwrap(), answer)
        }

        /// An AI of its own asks to be let in. What it is known by, and where the
        /// browser is sent for it.
        fn asked_for_an_ai(&self) -> (String, String) {
            let ai = r#"{"client_name":"Draft helper","redirect_uris":["http://localhost:3118/callback"],"token_endpoint_auth_method":"none"}"#;
            let head = "POST /oauth/register HTTP/1.1\r\nContent-Type: application/json";
            let (status, answer) = self.ask(head, ai);
            assert_eq!(status, 201, "{answer}");
            let client = between(&answer, r#""client_id":""#, "\"").to_owned();
            let asks = format!(
                "GET /oauth/authorize?response_type=code&client_id={client}&redirect_uri={BACK}&state=s1&code_challenge={CHALLENGE}&code_challenge_method=S256&resource={} HTTP/1.1",
                self.resource()
            );
            let (status, answer) = self.ask(&asks, "");
            assert_eq!(status, 303, "{answer}");
            (client, between(&answer, "location: ", "\r\n").to_owned())
        }

        /// What it proves itself with, once the browser came back to it.
        fn redeemed(&self, client: &str, came_to: &str) -> String {
            let code = between(came_to, "code=", "&");
            let form = format!(
                "grant_type=authorization_code&client_id={client}&code={code}&code_verifier={VERIFIER}&redirect_uri={BACK}&resource={}",
                self.resource()
            );
            let head =
                "POST /oauth/token HTTP/1.1\r\nContent-Type: application/x-www-form-urlencoded";
            let (status, answer) = self.ask(head, &form);
            assert_eq!(status, 200, "{answer}");
            between(&answer, r#""access_token":""#, "\"").to_owned()
        }

        fn resource(&self) -> String {
            format!("http://localhost:{}/mcp", self.port)
        }

        fn tools(&self, token: &str) -> (u16, String) {
            let head = format!(
                "POST /mcp HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-11-25"
            );
            self.ask(
                &head,
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
            )
        }
    }

    /// Something sent that tells once it was heard to its end.
    struct Sent {
        rest: Option<Bytes>,
        is_heard: Arc<AtomicBool>,
    }

    impl http_body::Body for Sent {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<std::result::Result<Frame<Bytes>, Infallible>>> {
            let rest = self.rest.take();
            self.is_heard.store(rest.is_none(), Ordering::Relaxed);
            Poll::Ready(rest.map(|rest| Ok(Frame::data(rest))))
        }
    }

    /// The status whoever sends this is told, and whether all of it was heard.
    fn told(path: &str, sent: Bytes) -> (StatusCode, bool) {
        let lab = Lab::set_up();
        let page = Arc::new(Page::new(&lab.outside, &lab.places, &lab.events));
        let is_heard = Arc::new(AtomicBool::new(false));
        let sent = Body::new(Sent {
            rest: Some(sent),
            is_heard: is_heard.clone(),
        });
        let request = http::Request::post(path).body(sent).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let answered = runtime.block_on(answer(page, request));
        (answered.status(), is_heard.load(Ordering::Relaxed))
    }

    #[test]
    fn whoever_calls_gate_while_it_does_not_run_is_heard_out_and_told() {
        let told = told("/mcp", Bytes::from_static(b"{}"));
        assert_eq!(told, (StatusCode::SERVICE_UNAVAILABLE, true));
    }

    #[test]
    fn whoever_sends_too_long_a_form_is_heard_out_and_told() {
        let told = told(LOGIN, vec![b'a'; LONGEST + 1].into());
        assert_eq!(told, (StatusCode::PAYLOAD_TOO_LARGE, true));
    }

    #[test]
    fn a_form_as_long_as_one_may_be_is_read() {
        let (status, is_heard) = told(LOGIN, vec![b'a'; LONGEST].into());
        assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(is_heard);
    }

    #[test]
    fn whoever_has_the_token_of_a_run_calls_gate_through_the_desk() {
        let site = Site::open();
        let up = site.lab.outside.up().unwrap();
        let (run, token) = up.gate.open_run(Subject::Task("12".into())).unwrap();
        let (status, answer) = site.tools(token.expose());
        assert_eq!(status, 200, "{answer}");
        assert!(answer.contains("gate__withdraw"), "{answer}");
        assert_eq!(site.tools("guessed").0, 401);
        up.gate.close_run(&run).unwrap();
        assert_eq!(site.tools(token.expose()).0, 401);
    }

    #[test]
    fn an_ai_asks_through_the_desk_and_a_rule_for_it_stays_one_after_its_end() {
        let site = Site::open();
        let (status, answer) = site.ask("GET /.well-known/oauth-authorization-server HTTP/1.1", "");
        assert_eq!(status, 200, "{answer}");
        let (client, to) = site.asked_for_an_ai();
        let page = format!("http://localhost:{}{}?id=", site.port, outside::ASKED_AT);
        let id = to.strip_prefix(&page).expect(&to);

        let ask = format!("GET {}?id={id} HTTP/1.1", outside::ASKED_AT);
        let (_, answer) = site.ask(&ask, "");
        assert!(answer.contains(&format!("location: /login?asks={id}\r\n")));

        let up = site.lab.outside.up().unwrap();
        assert_eq!(up.gate.grant_asked(id).unwrap().redirect, BACK);
        let tools = Vec::new();
        let to = (up.gate).grant(id, Confirmed::by_the_person(), GrantAnswer::Allow { tools });
        let token = site.redeemed(&client, &to.unwrap().to);
        let (status, answer) = site.tools(&token);
        assert_eq!(status, 200, "{answer}");

        let known = || site.lab.outside.directory().unwrap().ais();
        let ai = up.gate.ais().remove(0).id;
        assert_eq!(known(), [ai.as_str()]);
        assert!(up.gate.end_ai(&ai).unwrap());
        assert_eq!(site.tools(&token).0, 401);
        assert_eq!(known(), [ai.as_str()]);
    }

    /// The proxy of a run beside the site, and the port the secretary has of it.
    fn proxy(site: &Site) -> (Proxy, u16) {
        let config = Config::read(&site.lab.places.config()).unwrap();
        let desk = format!("127.0.0.1:{}", site.port);
        let proxy = Proxy::new(Hosts::new(&[desk]).unwrap(), Desk::of(&config.web));
        let port = site.runtime.block_on(proxy.listen()).unwrap();
        proxy.is_known_as(port);
        (proxy, port)
    }

    fn sent(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn list_tools(at: &str, port: u16) -> String {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
        format!(
            "POST {at} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-11-25\r\nAuthorization: Bearer guessed\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn a_run_reaches_gate_through_its_proxy_without_knowing_its_token() {
        let site = Site::open();
        let up = site.lab.outside.up().unwrap();
        let (run, token) = up.gate.open_run(Subject::Task("12".into())).unwrap();
        let (proxy, port) = proxy(&site);
        assert!(sent(port, &list_tools("/mcp", port)).starts_with("HTTP/1.1 503"));

        proxy.lead_as(Some(token.expose().into()));
        let whole = format!("http://127.0.0.1:{port}/mcp");
        let tunnel = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n");
        for request in [
            list_tools("/mcp", port),
            list_tools(&whole, port),
            format!("{tunnel}{}", list_tools("/mcp", port)),
        ] {
            let answer = sent(port, &request);
            assert!(answer.contains("gate__withdraw"), "{answer}");
            assert!(!answer.contains(token.expose()), "{answer}");
        }

        up.gate.close_run(&run).unwrap();
        assert!(sent(port, &list_tools("/mcp", port)).starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn a_run_reaches_nothing_of_the_desk_but_gate() {
        let site = Site::open();
        let up = site.lab.outside.up().unwrap();
        let (_, token) = up.gate.open_run(Subject::Task("12".into())).unwrap();
        let (proxy, port) = proxy(&site);
        proxy.lead_as(Some(token.expose().into()));
        for path in [
            "/",
            "/login",
            "/settings",
            "/gate/keys/any",
            "/oauth/register",
            "/oauth/authorize?client_id=x",
            "/.well-known/oauth-authorization-server",
            "/mcp/../login",
            "/mcp?x",
        ] {
            let whole = format!("http://127.0.0.1:{port}{path}");
            for at in [path, &whole] {
                let answer = sent(port, &list_tools(at, port));
                assert!(answer.starts_with("HTTP/1.1 404"), "{at}: {answer}");
            }
        }
        // Not even where the person let the secretary reach that address.
        for name in ["127.0.0.1", "localhost"] {
            let desk = format!("{name}:{}", site.port);
            for request in [
                format!("GET http://{desk}/login HTTP/1.1\r\nHost: {desk}\r\n\r\n"),
                format!("CONNECT {desk} HTTP/1.1\r\n\r\n"),
            ] {
                let answer = sent(port, &request);
                assert!(!answer.starts_with("HTTP/1.1 200"), "{answer}");
            }
        }
        // What follows a call in the same connection reaches nobody.
        let more = format!(
            "{}GET /login HTTP/1.1\r\nHost: x\r\n\r\n",
            list_tools("/mcp", port)
        );
        assert_eq!(sent(port, &more).matches("HTTP/1.1 ").count(), 1);
    }

    #[test]
    fn the_token_of_a_run_opens_no_page_of_the_desk() {
        let site = Site::open();
        let up = site.lab.outside.up().unwrap();
        let (_, token) = up.gate.open_run(Subject::Task("12".into())).unwrap();
        for path in ["/", "/settings", "/mcp/", "/MCP"] {
            let head = format!(
                "GET {path} HTTP/1.1\r\nAuthorization: Bearer {}",
                token.expose()
            );
            let (status, answer) = site.ask(&head, "");
            assert_eq!(status, 303, "{path}");
            assert!(answer.contains("location: /login"), "{answer}");
        }
    }

    /// Gate looks at the kind of a token before it asks the service, so nothing
    /// leaves this computer here.
    #[test]
    fn what_is_typed_into_the_form_goes_to_gate_and_the_page_tells_what_came_of_it() {
        let site = Site::open();
        let new = NewAccount {
            name: "hub".into(),
            service: "github".into(),
            person: None,
            description: None,
            replace: false,
        };
        let back = "/accounts/connect";
        let begin = || {
            let by = Confirmed::by_the_person();
            Beyond::connect(&site.lab.outside, Connecting::Keys(new.clone()), back, by).unwrap()
        };
        let form = begin();
        assert_eq!(form.fields, ["token"]);
        assert!(entrance::leads_to_gate(&form.post_to));
        let origin = format!("http://localhost:{}", site.port);
        let hand_in = |path: &str, origin: &str| {
            let head = format!(
                "POST {path} HTTP/1.1\r\nOrigin: {origin}\r\nContent-Type: application/x-www-form-urlencoded"
            );
            site.ask(&head, "token=of-another-kind")
        };
        assert_eq!(hand_in(&form.post_to, "null").0, 403);
        let (status, answer) = hand_in(&form.post_to, &origin);
        assert_eq!(status, 303, "{answer}");
        assert!(answer.contains("/accounts/connect?failed=malformed_request"));
        assert!(!answer.contains("of-another-kind"), "{answer}");
        assert_eq!(hand_in(&form.post_to, &origin).0, 404);
        assert!(site.lab.outside.accounts().unwrap().is_empty());
    }

    #[test]
    fn without_a_gate_nobody_is_let_wait_for_one() {
        let site = Site::open();
        site.lab.outside.stop();
        assert_eq!(site.tools("any").0, 503);
        assert_eq!(site.ask("POST /gate/keys/any HTTP/1.1", "").0, 503);
        assert_eq!(site.ask("GET /login HTTP/1.1", "").0, 200);
    }
}
