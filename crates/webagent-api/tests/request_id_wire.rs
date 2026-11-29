//! Echter Wire-Test: X-Request-Id in JSON-Antwort, SSE-Header und Bench-Event.
//!
//! Der Accept-Loop von `serve()` ist privat und blockiert; hier wird statt-
//! dessen ein One-Shot-Server aus den oeffentlichen Bausteinen
//! `read_http_request` + `route_request` gebaut. Damit sind Request, Antwort-
//! bytes und Request-ID echt – nur der Accept-Teil ist testlokal.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use webagent_api::api_bridge::{read_http_request, route_request, BridgeConfig};
use webagent_core::bench_events;

fn spawn_two_shots() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
    let addr = listener.local_addr().expect("local addr");
    let config = BridgeConfig {
        bind: addr,
        brain: "chatgpt".into(),
        timeout_secs: None,
        headless: true,
        api_key: "test-key".into(),
        fake_reply: Some("WIRE_OK".into()),
        auto_tool_choice_required: false,
    };
    thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            if let Ok(req) = read_http_request(&mut stream) {
                let _ = route_request(&mut stream, &req, &config);
            }
            // stream drop = close -> read_to_end beim Client endet.
        }
    });
    addr
}

fn exchange(addr: SocketAddr, req: &str) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    stream.write_all(req.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    let _ = stream.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn x_request_id_korreliert_json_sse_und_bench_events() {
    let before = bench_events::len();
    let addr = spawn_two_shots();

    let json = exchange(
        addr,
        "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-key\r\nX-Request-Id: req_it_json\r\nConnection: close\r\n\r\n",
    );
    assert!(json.starts_with("HTTP/1.1 200 OK\r\n"), "{json}");
    assert!(json.contains("X-Request-Id: req_it_json\r\n"), "{json}");
    assert!(
        json.contains("Content-Type: application/json; charset=utf-8\r\n"),
        "{json}"
    );

    let body = r#"{"model":"webagent/chatgpt","stream":true,"messages":[{"role":"user","content":"ping"}]}"#;
    let sse = exchange(
        addr,
        &format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-key\r\nContent-Type: application/json\r\nX-Request-Id: req_it_sse\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(sse.starts_with("HTTP/1.1 200 OK\r\n"), "{sse}");
    assert!(
        sse.contains("Content-Type: text/event-stream; charset=utf-8\r\n"),
        "{sse}"
    );
    assert!(sse.contains("X-Request-Id: req_it_sse\r\n"), "{sse}");
    assert!(!sse.contains("Content-Length:"), "{sse}");
    assert!(sse.contains("data:"), "{sse}");

    let events = bench_events::snapshot_since(before);
    assert!(
        events
            .iter()
            .any(|event| event.text.contains("request_id=req_it_json")),
        "JSON-ID fehlt im Bench-Event: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| event.text.contains("request_id=req_it_sse")),
        "SSE-ID fehlt im Bench-Event: {events:?}"
    );
}
