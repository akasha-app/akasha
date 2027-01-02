//! Requests as they go over the wire, and calls of tools.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;

pub struct Answer {
    pub status: u16,
    head: String,
    pub body: String,
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        let lines = self.head.lines().filter_map(|line| line.split_once(": "));
        let mut named = lines.filter(|(one, _)| one.eq_ignore_ascii_case(name));
        named.next().map(|(_, value)| value)
    }

    /// Where the browser is sent.
    pub fn to(&self) -> &str {
        let to = self.header("location");
        to.unwrap_or_else(|| panic!("{} {}", self.status, self.body))
    }
}

/// `head` is the line of the request and its headers.
pub fn ask(port: u16, head: &str, body: &str) -> Answer {
    let (answer, came) = sent(port, head, body);
    let asked = head.lines().next().unwrap_or_default();
    if let Err(error) = came {
        panic!("{asked}: {error} after {answer:?}");
    }
    let whole = answer.split_once("\r\n\r\n");
    let (head, body) = whole.unwrap_or_else(|| panic!("{asked}: no answer but {answer:?}"));
    Answer {
        status: head[9..12].parse().unwrap(),
        head: head.into(),
        body: body.into(),
    }
}

/// Everything that comes back, which is nothing where the other side ends, and
/// whether the connection was closed in order.
fn sent(port: u16, head: &str, body: &str) -> (String, std::io::Result<usize>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let length = body.len();
    write!(
        stream,
        "{head}\r\nHost: localhost:{port}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
    .unwrap();
    let mut answer = String::new();
    let came = stream.read_to_string(&mut answer);
    (answer, came)
}

/// Asks for something of the Model Context Protocol, with a token where the
/// port is not that of a proxy.
pub fn rpc(port: u16, token: Option<&str>, method: &str, params: Value) -> Answer {
    let (head, body) = request(token, method, params);
    ask(port, &head, &body)
}

/// The same for whoever is not there any more when the answer comes.
pub fn unanswered(port: u16, method: &str, params: Value) {
    let (head, body) = request(None, method, params);
    assert_eq!(sent(port, &head, &body).0, "");
}

fn request(token: Option<&str>, method: &str, params: Value) -> (String, String) {
    let token = token.map_or_else(String::new, |token| {
        format!("\r\nAuthorization: Bearer {token}")
    });
    let head = format!(
        "POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-11-25{token}"
    );
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    (head, body.to_string())
}

/// What a tool answered: `gate` tells of the call, `result` what came of it.
pub fn call(port: u16, token: Option<&str>, tool: &str, arguments: Value) -> Value {
    let params = json!({ "name": tool, "arguments": arguments });
    let answer = rpc(port, token, "tools/call", params);
    let told: Value = serde_json::from_str(&answer.body).expect(&answer.body);
    told["result"]["structuredContent"].clone()
}

/// The names of the tools whoever asks is shown.
pub fn tools(port: u16, token: Option<&str>) -> Vec<String> {
    let answer = rpc(port, token, "tools/list", json!({}));
    let told: Value = serde_json::from_str(&answer.body).expect(&answer.body);
    let tools = told["result"]["tools"].as_array().expect(&answer.body);
    let names = tools.iter().map(|one| one["name"].as_str().unwrap().into());
    names.collect()
}
