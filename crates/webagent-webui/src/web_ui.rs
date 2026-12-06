//! Lokale Web-UI: eingebettete Assets und Loopback-HTTP.
//!
//! T-201: eine portable Binary, kein Dateibaum neben der exe.
//! T-202: `/api/*` sitzt auf SessionService/Doctor (siehe `web_ui_api`).
//! T-203: Grok-Layout-Prototyp in `web/index.html` (Fake, ohne Backend).

use crate::web_ui_api::{dispatch, UiState};
use std::{
    io::Write,
    net::{SocketAddr, TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::Duration,
};

const INDEX_HTML: &str = include_str!("../web/index.html");
const HEALTH_JSON: &[u8] = br#"{"status":"ok","ui":"embedded"}"#;
const FORBIDDEN_UI: &[u8] = b"Forbidden: lokale UI-Anfrage erwartet";
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Standard-Loopback-Port der Web-UI und der/des gemeinsamen API-Bridge-Servers.
pub const DEFAULT_PORT: u16 = 8788;

/// Laufzeitkonfiguration. `bind` muss Loopback sein.
///
/// `api_bridge`: optionale OpenAI-/Anthropic-kompatible `/v1/*`-Rolle auf
/// demselben Listener (Token-Schutz bleibt). Wenn gesetzt, bedient `/health`
/// die Bridge-Health (Skripte fragen `service` ab); ohne gesetzte API-Rolle
/// liefert `/health` das UI-Asset.
#[derive(Clone, Debug)]
pub struct UiConfig {
    pub bind: SocketAddr,
    pub open_browser: bool,
    pub api_bridge: Option<webagent_api::api_bridge::BridgeConfig>,
}

/// Eingebettete Startseite (Compile-Zeit, keine Datei zur Laufzeit).
pub fn index_html() -> &'static str {
    INDEX_HTML
}

/// Liefert Content-Type und Bytes fuer einen GET-Pfad, oder `None`.
pub fn lookup(path: &str) -> Option<(&'static str, &'static [u8])> {
    let path = path.split('?').next().unwrap_or(path);
    match path {
        "/" | "/index.html" => Some(("text/html; charset=utf-8", INDEX_HTML.as_bytes())),
        "/health" => Some(("application/json", HEALTH_JSON)),
        _ => None,
    }
}

/// Bindet nur Loopback. `0.0.0.0` und aehnliches werden abgelehnt.
pub fn bind_listener(addr: SocketAddr) -> Result<TcpListener, String> {
    if !addr.ip().is_loopback() {
        return Err("Web-UI darf nur an eine Loopback-Adresse binden.".to_string());
    }
    TcpListener::bind(addr).map_err(|error| format!("Web-UI nicht bindbar: {error}"))
}

/// Host-Header auf Loopback pruefen. `evil.example` kann per DNS-Rebinding
/// zwar auf 127.0.0.1 zeigen, ist aber kein lokaler UI-Host und wird abgewiesen.
fn host_is_loopback(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    let name = if let Some(inside) = lower.strip_prefix('[') {
        inside.split(']').next().unwrap_or("")
    } else if lower.contains("::") {
        // Ungeklammertes IPv6 (z. B. `::1`) ist kein `host:port`.
        lower.as_str()
    } else if let Some((name, port)) = lower.rsplit_once(':') {
        if port.chars().all(|c| c.is_ascii_digit()) {
            name
        } else {
            lower.as_str()
        }
    } else {
        lower.as_str()
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1") || name.starts_with("127.")
}

/// Origin muss dieselbe Loopback-UI und derselbe Port sein. Fehlt der Origin
/// (curl, CLI), gilt die Host-Pruefung; Browser-CSRF von anderen Ports wird
/// damit abgewehrt.
fn origin_is_local(origin: &str, port: u16) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("http://") else {
        return false;
    };
    let (name, origin_port) = if let Some(inside) = rest.strip_prefix('[') {
        let name = inside.split(']').next().unwrap_or("");
        let after = inside.split_once(']').map_or("", |(_, after)| after);
        (name, after.strip_prefix(':'))
    } else if let Some((name, after)) = rest.rsplit_once(':') {
        (name, Some(after))
    } else {
        (rest, None)
    };
    let port_matches = origin_port.and_then(|value| value.parse::<u16>().ok()) == Some(port);
    host_is_loopback(name) && port_matches
}

/// Minimaler Gate fuer `/api/*`: lokaler Host, lokaler Origin und kein
/// cross-site Fetch. `/v1/*` bleibt separat ueber Bearer-Token geschuetzt.
fn is_local_ui_request(request: &webagent_api::api_bridge::HttpRequest, local_port: u16) -> bool {
    let Some(host) = request.header("host") else {
        return false;
    };
    if !host_is_loopback(host) {
        return false;
    }
    if let Some(origin) = request.header("origin") {
        if !origin_is_local(origin, local_port) {
            return false;
        }
    }
    if let Some(site) = request.header("sec-fetch-site") {
        if !matches!(
            site.trim().to_ascii_lowercase().as_str(),
            "none" | "same-origin" | "same-site"
        ) {
            return false;
        }
    }
    true
}

/// Startet den Dienst und blockiert.
pub fn serve(config: UiConfig) -> Result<(), String> {
    if let Some(bridge) = &config.api_bridge {
        webagent_api::api_bridge::validate_bridge_config(bridge)?;
    }
    let listener = bind_listener(config.bind)?;
    let local = listener
        .local_addr()
        .map_err(|error| format!("gebundene Adresse unlesbar: {error}"))?;
    let url = format!("http://{local}/");
    println!("[ui] Web-UI auf {url} (eingebettete Assets)");
    if config.api_bridge.is_some() {
        println!("[ui] API-Rolle aktiv: /v1/* auf {url} (Bearer-Schutz)");
    }
    if config.open_browser {
        open_browser(&url);
    }
    let state = Arc::new(UiState::default());
    let limiter = Arc::new(webagent_api::api_bridge::ConnectionLimiter::default());
    let guard = Arc::new(config);
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let state = Arc::clone(&state);
                let limiter = Arc::clone(&limiter);
                let config = Arc::clone(&guard);
                thread::spawn(move || {
                    if let Err(error) = handle_connection(&mut stream, &state, &config, &limiter) {
                        eprintln!("[ui] Anfrage verworfen: {error}");
                    }
                });
            }
            Err(error) => eprintln!("[ui] Verbindung nicht annehmbar: {error}"),
        }
    }
    Ok(())
}

fn open_browser(url: &str) {
    let result = {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/c", "start", "", url])
                .spawn()
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("xdg-open").arg(url).spawn()
        }
    };
    if let Err(error) = result {
        eprintln!("[ui] Browser nicht geoeffnet: {error} — URL: {url}");
    }
}

fn handle_connection(
    stream: &mut TcpStream,
    state: &UiState,
    config: &UiConfig,
    limiter: &Arc<webagent_api::api_bridge::ConnectionLimiter>,
) -> Result<(), String> {
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|error| format!("Lese-Timeout: {error}"))?;
    stream
        .set_write_timeout(Some(READ_TIMEOUT))
        .map_err(|error| format!("Schreib-Timeout: {error}"))?;
    let request = match webagent_api::api_bridge::read_http_request(stream) {
        Ok(request) => request,
        Err(error) => {
            webagent_api::api_bridge::write_http_response(
                stream,
                webagent_api::api_bridge::api_error(
                    webagent_api::api_bridge::ApiFlavor::OpenAi,
                    400,
                    &format!("Ungueltige HTTP-Anfrage: {error}"),
                ),
            )?;
            return Ok(());
        }
    };

    let is_bridge_path = config.api_bridge.is_some()
        && (request.path == "/health" || request.path.starts_with("/v1"));
    if is_bridge_path {
        let Some(permit) = limiter.try_acquire() else {
            webagent_api::api_bridge::write_http_response(
                stream,
                webagent_api::api_bridge::overload_response(),
            )?;
            return Ok(());
        };
        let _permit = permit;
        let bridge = config
            .api_bridge
            .as_ref()
            .expect("is_bridge_path setzt api_bridge");
        return webagent_api::api_bridge::route_request(stream, &request, bridge);
    }

    let path = request.path.as_str();
    let body = String::from_utf8_lossy(&request.body).into_owned();
    let local_port = stream
        .local_addr()
        .map(|addr| addr.port())
        .unwrap_or(config.bind.port());
    let (status, ctype, body_bytes) = if path.starts_with("/api/") {
        if !is_local_ui_request(&request, local_port) {
            (403, "text/plain; charset=utf-8", FORBIDDEN_UI.to_vec())
        } else {
            let resp = dispatch(&request.method, path, &request.query, &body, state);
            (resp.status, resp.content_type, resp.body)
        }
    } else if let Some((ctype, body)) = lookup(path) {
        (200, ctype, body.to_vec())
    } else {
        (404, "text/plain; charset=utf-8", b"not found".to_vec())
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(&body_bytes))
        .map_err(|error| format!("Schreiben: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream as StdTcp;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn index_ist_zur_compilezeit_eingebettet_und_klein() {
        let html = index_html();
        assert!(html.contains("WebAgent"));
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(
            html.len() < 48_000,
            "eingebettetes Prototyp-HTML muss kompakt bleiben (T-203), war {}",
            html.len()
        );
    }

    #[test]
    fn ui_ist_echt_an_die_api_angebunden_und_kompakt() {
        let html = index_html();
        assert!(html.contains("aria-live=\"polite\""));
        assert!(html.contains("prefers-reduced-motion"));
        assert!(html.contains("Zur Eingabe springen"));
        assert!(html.contains(":focus-visible"));
        assert!(html.contains("id=\"source-switch\""));
        assert!(html.contains("id=\"model-label\""));
        assert!(html.contains("id=\"source-save\""));
        assert!(
            html.contains("fetch("),
            "T-905: UI bedient die echte /api/*-Ebene, kein Fake-Prototyp mehr"
        );
        assert!(
            html.contains("\"/api/health/brains\""),
            "Health-Leiste muss live aus /api/health/brains gefuellt werden"
        );
        assert!(
            html.contains("\"/api/sessions\""),
            "Sitzungsliste muss aus der API kommen"
        );
        assert!(
            html.contains("events?since="),
            "Streaming-Deltas muessen ueber events?since= gepollt werden"
        );
        assert!(
            !html.contains("Fake-Prototyp"),
            "kein Fake-Hinweis mehr im eingebetteten UI"
        );
    }

    #[test]
    fn lookup_kennt_nur_eingebettete_pfade() {
        assert!(lookup("/").is_some());
        assert!(lookup("/index.html").is_some());
        assert!(lookup("/health").is_some());
        assert!(lookup("/missing").is_none());
    }

    #[test]
    fn nicht_loopback_wird_abgelehnt() {
        let addr: SocketAddr = "0.0.0.0:0".parse().unwrap();
        let err = bind_listener(addr).unwrap_err();
        assert!(err.contains("Loopback"));
    }

    fn test_config(api_bridge: Option<webagent_api::api_bridge::BridgeConfig>) -> UiConfig {
        UiConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            open_browser: false,
            api_bridge,
        }
    }

    fn test_bridge_config() -> webagent_api::api_bridge::BridgeConfig {
        webagent_api::api_bridge::BridgeConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            brain: "chatgpt".to_string(),
            timeout_secs: None,
            headless: true,
            api_key: "test-secret".to_string(),
            fake_reply: None,
            auto_tool_choice_required: false,
        }
    }

    #[test]
    fn get_index_ohne_dateien_auf_der_platte() {
        let listener = bind_listener("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok(mut stream) = listener.accept().map(|(s, _)| s) {
                let state = UiState::default();
                let config = test_config(None);
                let limiter = Arc::new(webagent_api::api_bridge::ConnectionLimiter::default());
                let _ = handle_connection(&mut stream, &state, &config, &limiter);
            }
        });
        thread::sleep(Duration::from_millis(20));
        let mut client = StdTcp::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        assert!(out.contains("HTTP/1.1 200"));
        assert!(out.contains("WebAgent"));
        assert!(out.contains("api/health/brains"));
    }

    fn one_shot_with_port<F>(
        build_request: F,
        api_bridge: Option<webagent_api::api_bridge::BridgeConfig>,
    ) -> (String, u16)
    where
        F: FnOnce(u16) -> Vec<u8>,
    {
        let listener = bind_listener("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok(mut stream) = listener.accept().map(|(s, _)| s) {
                let state = UiState::default();
                let config = test_config(api_bridge);
                let limiter = Arc::new(webagent_api::api_bridge::ConnectionLimiter::default());
                let _ = handle_connection(&mut stream, &state, &config, &limiter);
            }
        });
        thread::sleep(Duration::from_millis(20));
        let mut client = StdTcp::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
        client.write_all(&build_request(addr.port())).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        (out, addr.port())
    }

    fn one_shot(
        request: &[u8],
        api_bridge: Option<webagent_api::api_bridge::BridgeConfig>,
    ) -> String {
        let bytes = request.to_vec();
        one_shot_with_port(|_| bytes, api_bridge).0
    }

    #[test]
    fn post_session_laeuft_ueber_http_und_session_service() {
        let body = br#"{"brain":"chatgpt","task":"hi"}"#;
        let req = format!(
            "POST /api/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            std::str::from_utf8(body).unwrap()
        );
        let out = one_shot(req.as_bytes(), None);
        assert!(out.contains("HTTP/1.1 201"), "{out}");
        assert!(out.contains("\"run_id\""), "{out}");
        assert!(out.contains("chatgpt"), "{out}");
    }

    #[test]
    fn health_brains_laeuft_ueber_http_ohne_browser() {
        let out = one_shot(
            b"GET /api/health/brains HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            None,
        );
        assert!(out.contains("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"timestamp\""), "{out}");
        assert!(out.contains("\"brains\""), "{out}");
    }

    #[test]
    fn api_mit_lokalem_origin_und_host_laeuft() {
        let (out, _port) = one_shot_with_port(
            |port| {
                format!(
                    "GET /api/health/brains HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://localhost:{port}\r\nSec-Fetch-Site: same-origin\r\n\r\n"
                )
                .into_bytes()
            },
            None,
        );
        assert!(out.contains("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"brains\""), "{out}");
    }

    #[test]
    fn api_weist_fremden_origin_und_rebinding_host_ab() {
        for (host, origin, site) in [
            ("127.0.0.1", Some("https://evil.example"), None),
            ("evil.example", Some("http://evil.example"), None),
            ("127.0.0.1", None, Some("cross-site")),
        ] {
            let origin_line = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
            let site_line = site.map_or(String::new(), |s| format!("Sec-Fetch-Site: {s}\r\n"));
            let req = format!(
                "GET /api/health/brains HTTP/1.1\r\nHost: {host}\r\n{origin_line}{site_line}\r\n"
            );
            let out = one_shot(req.as_bytes(), None);
            assert!(out.contains("HTTP/1.1 403"), "host={host}: {out}");
            assert!(out.contains("Forbidden"), "{out}");
        }
    }

    #[test]
    fn api_post_mit_fremdem_origin_startet_keine_session() {
        let body = br#"{"brain":"chatgpt","task":"hi"}"#;
        let req = format!(
            "POST /api/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            std::str::from_utf8(body).unwrap()
        );
        let out = one_shot(req.as_bytes(), None);
        assert!(out.contains("HTTP/1.1 403"), "{out}");
        assert!(!out.contains("\"run_id\""), "{out}");
    }

    #[test]
    fn host_und_origin_pruefung_sind_portgenau() {
        assert!(host_is_loopback("127.0.0.1:8788"));
        assert!(host_is_loopback("[::1]:8788"));
        assert!(host_is_loopback("LOCALHOST"));
        assert!(!host_is_loopback("evil.example:8788"));
        assert!(origin_is_local("http://127.0.0.1:8788", 8788));
        assert!(origin_is_local("http://[::1]:8788", 8788));
        assert!(!origin_is_local("http://localhost:9999", 8788));
        assert!(!origin_is_local("https://localhost:8788", 8788));
        assert!(!origin_is_local("http://evil.example:8788", 8788));
    }

    #[test]
    fn api_rolle_bedient_v1_models_auf_gemeinsamen_listener() {
        let config = test_bridge_config();
        let out = one_shot(
            b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            Some(config),
        );
        assert!(out.contains("HTTP/1.1 401"), "{out}");
    }

    #[test]
    fn api_rolle_zugriff_mit_token_liefert_modellliste() {
        let config = test_bridge_config();
        let out = one_shot(
            b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-secret\r\n\r\n",
            Some(config),
        );
        assert!(out.contains("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"object\":\"list\""), "{out}");
        assert!(out.contains("\"auto\""), "{out}");
    }

    #[test]
    fn health_ohne_api_rolle_liefert_ui_asset() {
        let out = one_shot(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", None);
        assert!(out.contains("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"ui\":\"embedded\""), "{out}");
    }

    #[test]
    fn health_mit_api_rolle_liefert_bridge_health() {
        let config = test_bridge_config();
        let out = one_shot(
            b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            Some(config),
        );
        assert!(out.contains("HTTP/1.1 200"), "{out}");
        assert!(
            out.contains("\"service\":\"webagent-provider-bridge\""),
            "{out}"
        );
    }

    // Abschnitt: T-930 Smoke gegen den laufenden serve()-Listener.

    fn spawn_serve(config: UiConfig, port: u16) -> SocketAddr {
        let probe = bind_listener(format!("127.0.0.1:{port}").parse().unwrap()).unwrap();
        let addr = probe.local_addr().unwrap();
        drop(probe);
        let mut config = config;
        config.bind = addr;
        thread::spawn(move || {
            let _ = serve(config);
        });
        for _ in 0..50 {
            if StdTcp::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
                return addr;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("T-930 Smoke-Server wurde nicht erreichbar: {addr}");
    }

    fn smoke_request(addr: &SocketAddr, request: &[u8]) -> String {
        let mut client = StdTcp::connect_timeout(addr, Duration::from_secs(2)).unwrap();
        client.write_all(request).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        out
    }

    fn t930_config() -> UiConfig {
        UiConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            open_browser: false,
            api_bridge: Some(webagent_api::api_bridge::BridgeConfig {
                bind: "127.0.0.1:0".parse().unwrap(),
                brain: "auto".to_string(),
                timeout_secs: None,
                headless: true,
                api_key: "t930-secret".to_string(),
                fake_reply: Some("T930-FAKE-REPLY".to_string()),
                auto_tool_choice_required: false,
            }),
        }
    }

    #[test]
    fn smoke_ui_assets_health_sessions_chat_gegen_live_listener() {
        let addr = spawn_serve(t930_config(), 0);

        let root = smoke_request(&addr, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(root.contains("HTTP/1.1 200"), "UI-Asset: {root}");
        assert!(root.contains("WebAgent"), "UI-Asset: {root}");
        assert!(
            root.contains("api/health/brains"),
            "UI live verdrahtet: {root}"
        );

        let health = smoke_request(&addr, b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(health.contains("HTTP/1.1 200"), "Bridge-Health: {health}");
        assert!(
            health.contains("\"service\":\"webagent-provider-bridge\""),
            "Bridge-Health: {health}"
        );

        let brains = smoke_request(
            &addr,
            b"GET /api/health/brains HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(brains.contains("HTTP/1.1 200"), "/api-Health: {brains}");
        assert!(brains.contains("\"brains\""), "/api-Health: {brains}");

        let session_body = br#"{"brain":"auto","task":"hi"}"#;
        let sessions = format!(
            "POST /api/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            session_body.len(),
            std::str::from_utf8(session_body).unwrap()
        );
        let sessions = smoke_request(&addr, sessions.as_bytes());
        assert!(sessions.contains("HTTP/1.1 201"), "Sessions: {sessions}");
        assert!(sessions.contains("\"run_id\""), "Sessions: {sessions}");

        let chat_body = br#"{"model":"auto","messages":[{"role":"user","content":"hi"}]}"#;
        let chat = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nAuthorization: Bearer t930-secret\r\nContent-Length: {}\r\n\r\n{}",
            chat_body.len(),
            std::str::from_utf8(chat_body).unwrap()
        );
        let chat = smoke_request(&addr, chat.as_bytes());
        assert!(chat.contains("HTTP/1.1 200"), "Chat: {chat}");
        assert!(chat.contains("T930-FAKE-REPLY"), "Fake-Antwort: {chat}");
        assert!(chat.contains("\"role\":\"assistant\""), "Chat: {chat}");

        let chat_no_key = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            chat_body.len(),
            std::str::from_utf8(chat_body).unwrap()
        );
        let chat_no_key = smoke_request(&addr, chat_no_key.as_bytes());
        assert!(
            chat_no_key.contains("HTTP/1.1 401"),
            "Tokenschutz: {chat_no_key}"
        );
    }

    #[test]
    fn smoke_default_port_8788_laesst_sich_starten_wenn_frei() {
        if std::net::TcpListener::bind(("127.0.0.1", DEFAULT_PORT)).is_err() {
            eprintln!("t930: Port {DEFAULT_PORT} belegt, :8788-Smoke uebersprungen");
            return;
        }
        let addr = spawn_serve(t930_config(), DEFAULT_PORT);
        assert_eq!(addr.port(), DEFAULT_PORT);
        let health = smoke_request(&addr, b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(health.contains("HTTP/1.1 200"), "{health}");
        assert!(
            health.contains("\"service\":\"webagent-provider-bridge\""),
            "{health}"
        );
    }
}
