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
    use crate::outside::tests::Lab;
    use akasha_gate::Subject;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    /// The Desk's server beside a Gate that runs.
    struct Site {
        lab: Lab,
        port: u16,
        _runtime: tokio::runtime::Runtime,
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
            Self {
                lab,
                port,
                _runtime: runtime,
            }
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

    #[test]
    fn without_a_gate_nobody_is_let_wait_for_one() {
        let site = Site::open();
        site.lab.outside.stop();
        assert_eq!(site.tools("any").0, 503);
        assert_eq!(site.ask("POST /gate/keys/any HTTP/1.1", "").0, 503);
        assert_eq!(site.ask("GET /login HTTP/1.1", "").0, 200);
    }
}
