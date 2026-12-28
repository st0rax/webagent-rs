//! Minimaler HTTPS-Client (T-601): HTTP/1.1 über tokio-rustls + webpki-roots.
//!
//! Kein `reqwest`, kein Hyper, kein System-OpenSSL. Keys in `providers.json`
//! nur als Umgebungsvariablen-Namen.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Obergrenze fuer manuelle Provider-Antworten. Ohne diese Grenze konnte ein
/// Endpunkt den Speicher des Prozesses mit einem endlosen Body fuellen; der
/// 30-Sekunden-Timeout allein begrenzt nur die Zeit, nicht die Groesse.
const MAX_RESPONSE_BYTES: u64 = 8 * 1024 * 1024;

/// Eine manuelle API-Quelle fuer einen Brain (oder `default` = Browser).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSource {
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default)]
    pub base_url_env: Option<String>,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

fn default_source() -> String {
    "default".to_string()
}

impl Default for ProviderSource {
    fn default() -> Self {
        Self {
            source: default_source(),
            base_url_env: None,
            api_key_env: None,
            model: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProvidersFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub brains: BTreeMap<String, ProviderSource>,
}

impl ProvidersFile {
    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("providers.json nicht lesbar: {e}"))?;
        let parsed: ProvidersFile =
            serde_json::from_str(&raw).map_err(|e| format!("providers.json ungueltig: {e}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn load_default() -> Result<Self, String> {
        let path = webagent_core::config::data_dir().join("providers.json");
        if !path.exists() {
            return Ok(Self {
                version: 1,
                brains: BTreeMap::new(),
            });
        }
        Self::load_path(&path)
    }

    fn validate(&self) -> Result<(), String> {
        for (brain, src) in &self.brains {
            if src.source.trim().is_empty() {
                return Err(format!("Brain {brain}: leere Quelle"));
            }
            if let Some(key) = &src.api_key_env {
                if key.contains("sk-") || key.len() > 80 {
                    return Err(format!(
                        "Brain {brain}: api_key_env sieht nach Klartext-Secret aus, nur Env-Name erlaubt"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn source_of(&self, brain: &str) -> ProviderSource {
        self.brains.get(brain).cloned().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpsResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// GET über TLS 1.2+ mit webpki-roots.
pub fn https_get(url: &str) -> Result<HttpsResponse, String> {
    https_request("GET", url, None, &[])
}

/// POST `application/json`.
pub fn https_post_json(url: &str, body: &[u8]) -> Result<HttpsResponse, String> {
    https_request(
        "POST",
        url,
        Some(body),
        &[("content-type", "application/json")],
    )
}

fn https_request(
    method: &str,
    url: &str,
    body: Option<&[u8]>,
    extra: &[(&str, &str)],
) -> Result<HttpsResponse, String> {
    let (host, port, path) = split_https_url(url)?;
    let server_name = rustls::pki_types::ServerName::try_from(host.clone())
        .map_err(|e| format!("TLS-Servername: {e}"))?;
    let config = client_config()?;
    let connector = tokio_rustls::TlsConnector::from(config);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    rt.block_on(async {
        let stream = tokio::time::timeout(
            CONNECT_TIMEOUT,
            tokio::net::TcpStream::connect((host.as_str(), port)),
        )
        .await
        .map_err(|_| format!("Connect-Timeout {host}:{port}"))?
        .map_err(|e| format!("Connect {host}:{port}: {e}"))?;
        let mut tls = connector
            .connect(server_name, stream)
            .await
            .map_err(|e| format!("TLS-Handshake: {e}"))?;
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: webagent/0.11\r\nConnection: close\r\nAccept: */*\r\n"
        );
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(b) = body {
            req.push_str(&format!("Content-Length: {}\r\n", b.len()));
        }
        req.push_str("\r\n");
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        tls.write_all(req.as_bytes())
            .await
            .map_err(|e| format!("Request schreiben: {e}"))?;
        if let Some(b) = body {
            tls.write_all(b)
                .await
                .map_err(|e| format!("Body schreiben: {e}"))?;
        }
        tls.flush().await.map_err(|e| format!("Flush: {e}"))?;
        let mut buf = Vec::new();
        // Ein Byte ueber die Grenze lesen, damit Ueberschreitung erkennbar
        // bleibt; parse_http_response bekommt nie einen abgeschnittenen Body.
        let mut limited = tls.take(MAX_RESPONSE_BYTES + 1);
        tokio::time::timeout(READ_TIMEOUT, limited.read_to_end(&mut buf))
            .await
            .map_err(|_| "Lese-Timeout".to_string())?
            .map_err(|e| format!("Lesen: {e}"))?;
        check_response_size(buf.len())?;
        parse_http_response(&buf)
    })
}

fn check_response_size(len: usize) -> Result<(), String> {
    if (len as u64) > MAX_RESPONSE_BYTES {
        Err(format!(
            "HTTPS-Antwort zu gross: {len} Bytes (Limit {MAX_RESPONSE_BYTES})"
        ))
    } else {
        Ok(())
    }
}

fn client_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

pub(crate) fn split_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Nur https:// wird unterstuetzt.".to_string())?;
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.split_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("Ungueltiger Port: {p}"))?,
        ),
        None => (hostport.to_string(), 443),
    };
    if host.is_empty() {
        return Err("Host fehlt.".to_string());
    }
    Ok((host, port, path))
}

pub(crate) fn parse_http_response(raw: &[u8]) -> Result<HttpsResponse, String> {
    let text = std::str::from_utf8(raw).map_err(|_| "Antwort ist nicht UTF-8.".to_string())?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or_else(|| "HTTP-Kopf fehlt.".to_string())?;
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Statuszeile unlesbar: {status_line}"))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    Ok(HttpsResponse {
        status,
        headers,
        body: body.as_bytes().to_vec(),
    })
}

/// Obergrenze fuer Release-Downloads. Die Windows-EXE liegt ueber dem
/// 8-MiB-Limit der JSON-Antworten, deshalb gilt diese Grenze nur fuer den
/// Datei-Download und nicht fuer `https_get`.
pub const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DOWNLOAD_REDIRECTS: usize = 5;
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_HEADER_BYTES: usize = 64 * 1024;

enum DownloadStep {
    Done(u64),
    Redirect(String),
}

/// Laedt eine `https://`-URL in eine Datei. Folgt nur HTTPS-Redirects und
/// begrenzt Anzahl und Groesse. Der JSON-Client bleibt bei 8 MiB.
pub fn https_download_to_file(url: &str, dest: &Path, max_bytes: u64) -> Result<u64, String> {
    if max_bytes == 0 || max_bytes > MAX_DOWNLOAD_BYTES {
        return Err(format!(
            "Download-Limit {max_bytes} liegt ausserhalb von 1..={MAX_DOWNLOAD_BYTES}"
        ));
    }
    let mut current = url.to_string();
    let mut hops = 0usize;
    loop {
        match download_once(&current, dest, max_bytes) {
            Ok(DownloadStep::Done(n)) => return Ok(n),
            Ok(DownloadStep::Redirect(next)) => {
                hops += 1;
                if hops > MAX_DOWNLOAD_REDIRECTS {
                    let _ = std::fs::remove_file(dest);
                    return Err(format!(
                        "Zu viele HTTPS-Redirects (Limit {MAX_DOWNLOAD_REDIRECTS})"
                    ));
                }
                current = next;
            }
            Err(err) => {
                let _ = std::fs::remove_file(dest);
                return Err(err);
            }
        }
    }
}

fn resolve_download_redirect(current: &str, location: &str) -> Result<String, String> {
    let location = location.trim();
    let next = if location.starts_with("https://") {
        location.to_string()
    } else if location.starts_with('/') {
        let (host, port, _) = split_https_url(current)?;
        if port == 443 {
            format!("https://{host}{location}")
        } else {
            format!("https://{host}:{port}{location}")
        }
    } else {
        return Err(format!("Redirect ohne HTTPS-Ziel: {location}"));
    };
    if !next.starts_with("https://") {
        return Err(format!("Redirect ohne HTTPS-Ziel: {next}"));
    }
    Ok(next)
}

fn download_once(url: &str, dest: &Path, max_bytes: u64) -> Result<DownloadStep, String> {
    let (host, port, path) = split_https_url(url)?;
    let server_name = rustls::pki_types::ServerName::try_from(host.clone())
        .map_err(|e| format!("TLS-Servername: {e}"))?;
    let config = client_config()?;
    let connector = tokio_rustls::TlsConnector::from(config);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    rt.block_on(async {
        let stream = tokio::time::timeout(
            CONNECT_TIMEOUT,
            tokio::net::TcpStream::connect((host.as_str(), port)),
        )
        .await
        .map_err(|_| format!("Connect-Timeout {host}:{port}"))?
        .map_err(|e| format!("Connect {host}:{port}: {e}"))?;
        let mut tls = connector
            .connect(server_name, stream)
            .await
            .map_err(|e| format!("TLS-Handshake: {e}"))?;
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: webagent/0.11\r\nConnection: close\r\nAccept: */*\r\n\r\n"
        );
        use tokio::io::{AsyncWriteExt, BufReader};
        tls.write_all(req.as_bytes())
            .await
            .map_err(|e| format!("Request schreiben: {e}"))?;
        tls.flush().await.map_err(|e| format!("Flush: {e}"))?;
        let mut reader = BufReader::new(tls);
        let (status, headers) = tokio::time::timeout(DOWNLOAD_READ_TIMEOUT, read_http_headers(&mut reader))
            .await
            .map_err(|_| "Lese-Timeout".to_string())??;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = headers
                .iter()
                .find(|(k, _)| k == "location")
                .map(|(_, v)| v.as_str())
                .ok_or_else(|| format!("Redirect {status} ohne Location"))?;
            return Ok(DownloadStep::Redirect(resolve_download_redirect(url, location)?));
        }
        if status != 200 {
            return Err(format!("HTTP {status} von {url}"));
        }
        let written = tokio::time::timeout(
            DOWNLOAD_READ_TIMEOUT,
            stream_body_to_file(&mut reader, &headers, dest, max_bytes),
        )
        .await
        .map_err(|_| "Lese-Timeout".to_string())??;
        Ok(DownloadStep::Done(written))
    })
}

async fn read_http_headers<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
) -> Result<(u16, Vec<(String, String)>), String> {
    use tokio::io::AsyncBufReadExt;
    let mut raw = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = reader
            .read_until(b'\n', &mut line)
            .await
            .map_err(|e| format!("Header lesen: {e}"))?;
        if n == 0 {
            return Err("HTTP-Kopf fehlt.".to_string());
        }
        raw.extend_from_slice(&line);
        if raw.len() > MAX_HEADER_BYTES {
            return Err("HTTP-Kopf zu gross.".to_string());
        }
        if raw.ends_with(b"\r\n\r\n") || raw.ends_with(b"\n\n") {
            break;
        }
    }
    let text = std::str::from_utf8(&raw).map_err(|_| "HTTP-Kopf ist nicht UTF-8.".to_string())?;
    let mut lines = text.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Statuszeile unlesbar: {status_line}"))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    Ok((status, headers))
}

async fn stream_body_to_file<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    headers: &[(String, String)],
    dest: &Path,
    max_bytes: u64,
) -> Result<u64, String> {
    use std::io::Write;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    let chunked = headers
        .iter()
        .any(|(k, v)| k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked"));
    let mut file = std::fs::File::create(dest).map_err(|e| format!("Download-Ziel: {e}"))?;
    let mut written = 0u64;
    if chunked {
        loop {
            let mut line = String::new();
            reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("Chunk lesen: {e}"))?;
            let size_text = line.trim().split(';').next().unwrap_or("").trim();
            let size = u64::from_str_radix(size_text, 16)
                .map_err(|_| format!("Chunk-Groesse unlesbar: {size_text}"))?;
            if size == 0 {
                break;
            }
            written = written
                .checked_add(size)
                .ok_or_else(|| "Download-Groesse uebergelaufen".to_string())?;
            if written > max_bytes {
                return Err(format!(
                    "Download zu gross: {written} Bytes (Limit {max_bytes})"
                ));
            }
            let mut left = size;
            while left > 0 {
                let buf = reader
                    .fill_buf()
                    .await
                    .map_err(|e| format!("Chunk lesen: {e}"))?;
                if buf.is_empty() {
                    return Err("Chunk unvollstaendig.".to_string());
                }
                let take = (left as usize).min(buf.len());
                file.write_all(&buf[..take])
                    .map_err(|e| format!("Download schreiben: {e}"))?;
                reader.consume(take);
                left -= take as u64;
            }
            let mut crlf = [0u8; 2];
            reader
                .read_exact(&mut crlf)
                .await
                .map_err(|e| format!("Chunk-Ende lesen: {e}"))?;
            if crlf != *b"\r\n" {
                return Err("Chunk-Ende fehlt.".to_string());
            }
        }
    } else {
        let limit = headers
            .iter()
            .find(|(k, _)| k == "content-length")
            .and_then(|(_, v)| v.parse::<u64>().ok());
        if let Some(len) = limit {
            if len > max_bytes {
                return Err(format!(
                    "Download zu gross: {len} Bytes (Limit {max_bytes})"
                ));
            }
        }
        loop {
            let buf = reader
                .fill_buf()
                .await
                .map_err(|e| format!("Download lesen: {e}"))?;
            if buf.is_empty() {
                break;
            }
            let mut take = buf.len();
            if let Some(len) = limit {
                let remain = len.saturating_sub(written);
                if remain == 0 {
                    break;
                }
                take = take.min(remain as usize);
            }
            written = written
                .checked_add(take as u64)
                .ok_or_else(|| "Download-Groesse uebergelaufen".to_string())?;
            if written > max_bytes {
                return Err(format!(
                    "Download zu gross: {written} Bytes (Limit {max_bytes})"
                ));
            }
            file.write_all(&buf[..take])
                .map_err(|e| format!("Download schreiben: {e}"))?;
            reader.consume(take);
        }
        if let Some(len) = limit {
            if written != len {
                return Err(format!(
                    "Download unvollstaendig: {written} von {len} Bytes"
                ));
            }
        }
    }
    file.flush().map_err(|e| format!("Download flush: {e}"))?;
    Ok(written)
}

/// Release-Artefakt muss unter 10 MB bleiben (Plan Phase 6).
pub fn release_binary_within_budget(path: &Path) -> Result<u64, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Binary nicht lesbar: {e}"))?;
    let n = meta.len();
    if n >= 10 * 1024 * 1024 {
        return Err(format!("Release-Binary {n} Bytes liegt nicht unter 10 MB"));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cargo_toml_hat_rustls_und_kein_reqwest() {
        let toml = include_str!("../Cargo.toml");
        assert!(toml.contains("tokio-rustls"));
        assert!(toml.contains("webpki-roots"));
        let dep_lines: Vec<&str> = toml
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect();
        let joined = dep_lines.join("\n");
        assert!(!joined.contains("reqwest"));
        assert!(!joined.contains("native-tls"));
        assert!(!joined.contains("openssl-sys"));
    }

    #[test]
    fn download_lehnt_http_und_fremde_redirects_ab() {
        let dest = std::env::temp_dir().join(format!("wa-dl-{}", std::process::id()));
        let err = https_download_to_file("http://example.com/a", &dest, 1024).unwrap_err();
        assert!(err.contains("https"), "{err}");
        let err = resolve_download_redirect("https://example.com/a", "http://evil.example/a")
            .unwrap_err();
        assert!(err.contains("HTTPS"), "{err}");
        let next =
            resolve_download_redirect("https://example.com/a", "https://cdn.example/b").unwrap();
        assert_eq!(next, "https://cdn.example/b");
        let next = resolve_download_redirect("https://example.com/a", "/pkg/app").unwrap();
        assert_eq!(next, "https://example.com/pkg/app");
    }

    #[test]
    fn split_https_url_host_path_port() {
        let (h, p, path) = split_https_url("https://example.com/v1/models").unwrap();
        assert_eq!(h, "example.com");
        assert_eq!(p, 443);
        assert_eq!(path, "/v1/models");
        let (h, p, path) = split_https_url("https://127.0.0.1:8443").unwrap();
        assert_eq!(h, "127.0.0.1");
        assert_eq!(p, 8443);
        assert_eq!(path, "/");
        assert!(split_https_url("http://x").is_err());
    }

    #[test]
    fn antwortgroesse_ist_begrenzt() {
        assert!(check_response_size(0).is_ok());
        assert!(check_response_size(MAX_RESPONSE_BYTES as usize).is_ok());
        let err = check_response_size(MAX_RESPONSE_BYTES as usize + 1).unwrap_err();
        assert!(err.contains("zu gross"), "{err}");
        assert!(err.contains("8388608"), "{err}");
    }

    #[test]
    fn parse_http_response_status_und_body() {
        let raw = b"HTTP/1.1 204 No Content\r\nX-Test: a\r\n\r\n";
        let r = parse_http_response(raw).unwrap();
        assert_eq!(r.status, 204);
        assert_eq!(r.headers[0].0, "x-test");
        assert!(r.body.is_empty());
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nhi";
        let r = parse_http_response(raw).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"hi");
    }

    #[test]
    fn providers_json_nur_env_namen_keine_secrets() {
        let dir = std::env::temp_dir().join(format!("wa-prov-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("providers.json");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(
            f,
            r#"{{"version":1,"brains":{{"claude":{{"source":"default"}},"chatgpt":{{"source":"openrouter","api_key_env":"OPENROUTER_API_KEY","base_url_env":"OPENROUTER_URL"}}}}}}"#
        )
        .unwrap();
        let file = ProvidersFile::load_path(&path).unwrap();
        assert_eq!(file.source_of("claude").source, "default");
        assert_eq!(
            file.source_of("chatgpt").api_key_env.as_deref(),
            Some("OPENROUTER_API_KEY")
        );
        assert_eq!(file.source_of("missing").source, "default");

        let bad = dir.join("bad.json");
        let mut f = std::fs::File::create(&bad).unwrap();
        write!(
            f,
            r#"{{"brains":{{"x":{{"source":"api","api_key_env":"sk-this-looks-like-a-plaintext-secret-value-xxxxxxxx"}}}}}}"#
        )
        .unwrap();
        assert!(ProvidersFile::load_path(&bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_budget_prueft_vorhandenes_artefakt() {
        for name in ["webagent.exe", "webagent"] {
            let p = Path::new("target/release").join(name);
            if p.exists() {
                let n = release_binary_within_budget(&p).unwrap();
                assert!(n > 0);
            }
        }
    }
}
