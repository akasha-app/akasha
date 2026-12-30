//! The paths of Gate that are part of this site. Gate checks for itself who
//! comes there, and what passes is none of the page's business: neither what a
//! run calls nor the keys of an account.

/// Whether whoever asks for this path wants Gate.
pub(super) fn leads_to_gate(path: &str) -> bool {
    path == "/mcp" || path.starts_with("/gate/")
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::outside::Connecting;
    use crate::outside::tests::Lab;
    use crate::proxy::{Desk, Hosts, Proxy};
    use akasha_gate::{Confirmed, NewAccount, Subject};
    use std::io::{Read, Write};
    use std::net::TcpStream;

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
            write!(
                stream,
                "{head}\r\nHost: localhost:{}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}",
                self.port
            )
            .unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            (answer[9..12].parse().unwrap(), answer)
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
