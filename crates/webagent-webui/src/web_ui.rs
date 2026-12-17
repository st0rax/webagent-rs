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
// Tests leben jetzt unter tests/webui/web_ui.rs (T-1089).
#[cfg(test)]
#[path = "../../../tests/webui/web_ui.rs"]
mod tests;
