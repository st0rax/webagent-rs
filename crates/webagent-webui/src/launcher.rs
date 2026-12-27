//! Doppelklick-Launcher: kleines Fenster mit Login-Status und Chat-Start.
//!
//! Bindet einen Mini-HTTP-Server auf einem ephemeren Loopback-Port und oeffnet
//! unter Windows bevorzugt Edge im App-Modus (`--app=`), damit kein Konflikt
//! mit der Bridge auf 8788 entsteht.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use webagent_core::config::available_brain_ids;
use webagent_transport::browser::WebBrainBackend;

const LAUNCHER_HTML: &str = include_str!("../web/launcher.html");
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Startet den Launcher (blockiert, bis der Prozess beendet wird).
pub fn serve(open_window: bool) -> Result<(), String> {
    if webagent_core::config::local_only_mode() {
        webagent_core::config::ensure_local_only_environment()
            .map_err(|error| format!("Local-only-Umgebung ungueltig: {error}"))?;
        webagent_core::worker_pool::assign_current_process_to_kill_on_exit_job()
            .map_err(|error| format!("Local-only-Cleanup-Guard nicht aktiv: {error}"))?;
        eprintln!("[launcher] local_only_job=active");
    }
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Launcher nicht bindbar: {e}"))?;
    let local = listener
        .local_addr()
        .map_err(|e| format!("gebundene Adresse unlesbar: {e}"))?;
    let url = format!("http://{local}/");
    eprintln!("[launcher] bereit auf {url}");
    let open_window = open_window && !webagent_core::config::local_only_mode();
    if open_window {
        open_launcher_window(&url);
    } else {
        free_console_after_open();
    }
    let exe = Arc::new(
        std::env::current_exe().map_err(|e| format!("eigene EXE nicht ermittelbar: {e}"))?,
    );
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let exe = Arc::clone(&exe);
                thread::spawn(move || {
                    if let Err(e) = handle_connection(&mut stream, &exe) {
                        eprintln!("[launcher] Anfrage verworfen: {e}");
                    }
                });
            }
            Err(e) => eprintln!("[launcher] Verbindung nicht annehmbar: {e}"),
        }
    }
    Ok(())
}

fn open_launcher_window(url: &str) {
    #[cfg(windows)]
    {
        // `cmd start` zerlegt Pfade mit "(x86)"; CreateProcess("msedge") findet
        // App-Paths nicht. ShellExecuteW ist der stabile Explorer-Weg.
        free_console_after_open();

        // Brave/Chrome vor Edge: msedge.exe kann hier als Stub sofort beenden
        // (Default-Browser ist Brave). Chromium --app= liefert das kompakte Fenster.
        let candidates = windows_chromium_candidates();
        let params = format!("--app={url} --window-size=480,760");
        let mut log = format!("url={url}\ncandidates={}\n", candidates.join(" | "));
        for browser in &candidates {
            if windows_shell_execute(browser, Some(&params)) {
                log.push_str(&format!("opened_via=ShellExecute browser={browser}\n"));
                let _ = std::fs::write(
                    std::env::temp_dir().join("webagent-launcher-open.log"),
                    &log,
                );
                return;
            }
            log.push_str(&format!("ShellExecute failed browser={browser}\n"));
        }
        if windows_shell_execute(url, None) {
            log.push_str("opened_via=ShellExecute url-fallback\n");
        } else {
            log.push_str("opened_via=FAILED\n");
            eprintln!("[launcher] Browser nicht geoeffnet — URL: {url}");
        }
        let _ = std::fs::write(
            std::env::temp_dir().join("webagent-launcher-open.log"),
            &log,
        );
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(windows)]
fn windows_shell_execute(file: &str, params: Option<&str>) -> bool {
    use std::os::windows::ffi::OsStrExt;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOWNORMAL: i32 = 1;
    let op = wide("open");
    let f = wide(file);
    let p = params.map(wide);
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            f.as_ptr(),
            p.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // MSDN: Rueckgabewerte <= 32 sind Fehlercodes.
    rc > 32
}

fn free_console_after_open() {
    #[cfg(windows)]
    {
        // SAFETY: nur dieser Prozess; Kinder via spawn_detached (Konsole/Fallback).
        #[link(name = "kernel32")]
        extern "system" {
            fn FreeConsole() -> i32;
        }
        unsafe {
            let _ = FreeConsole();
        }
    }
}

#[cfg(windows)]
fn windows_chromium_candidates() -> Vec<String> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<String>, p: String| {
        if !p.is_empty()
            && std::path::Path::new(&p).is_file()
            && !out.iter().any(|x| x.eq_ignore_ascii_case(&p))
        {
            out.push(p);
        }
    };
    // Default-Browser hier oft Brave; Edge-EXE kann als Stub sofort beenden.
    let suffixes = [
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
        r"Google\Chrome\Application\chrome.exe",
        r"Microsoft\Edge\Application\msedge.exe",
    ];
    for env_key in ["LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)"] {
        if let Ok(root) = std::env::var(env_key) {
            for suf in suffixes {
                push(&mut out, format!(r"{root}\{suf}"));
            }
        }
    }
    push(
        &mut out,
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
    );
    out
}

/// Routen mit moeglicherweise externer Wirkung oder Prozessverwaltung.
///
/// Im Local-only-Lauf bleiben nur lesende Agent-/Statusrouten und genau der
/// kontrollierte `/api/agents/message`-Turn offen.
fn local_only_forbidden_route(method: &str, path: &str) -> bool {
    let forbidden_paths = [
        "/api/login",
        "/api/login-all",
        "/api/chat",
        "/api/restart",
        "/api/evolve",
        "/api/evolve/history",
        "/api/update",
        "/api/update/check",
        "/api/info",
    ];
    if forbidden_paths.contains(&path) {
        return true;
    }
    if method == "POST"
        && matches!(
            path,
            "/api/agents"
                | "/api/align-accounts"
                | "/api/slot-email"
                | "/api/visibility"
                | "/api/pool"
                | "/api/switch"
        )
    {
        return true;
    }
    if method == "DELETE" && path.starts_with("/api/agents/") {
        return true;
    }
    false
}

fn handle_connection(stream: &mut TcpStream, exe: &std::path::Path) -> Result<(), String> {
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|e| format!("Lese-Timeout: {e}"))?;
    stream
        .set_write_timeout(Some(READ_TIMEOUT))
        .map_err(|e| format!("Schreib-Timeout: {e}"))?;

    let mut buf = vec![0u8; 64 * 1024];
    let n = stream
        .read(&mut buf)
        .map_err(|e| format!("Lesen fehlgeschlagen: {e}"))?;
    if n == 0 {
        return Ok(());
    }
    let raw = String::from_utf8_lossy(&buf[..n]);
    let (method, path, query, body) = parse_request(&raw)?;

    if webagent_core::config::local_only_mode() && local_only_forbidden_route(&method, &path) {
        return write_json(
            stream,
            403,
            json!({
                "error": "local_only_denied: route ist im Local-only-Modus gesperrt",
                "method": method,
                "path": path,
            }),
        );
    }

    // DELETE /api/agents/{name} — Pfad mit Segment, nicht nur Exact-Match.
    if method == "DELETE" && path.starts_with("/api/agents/") {
        let name = path.trim_start_matches("/api/agents/");
        return match delete_agent(name) {
            Ok(msg) => write_json(stream, 200, json!({ "message": msg })),
            Err(e) => write_json(stream, 404, json!({ "error": e })),
        };
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => write_response(
            stream,
            200,
            "text/html; charset=utf-8",
            LAUNCHER_HTML.as_bytes(),
        ),
        ("GET", "/api/agents") => match list_agents() {
            Ok(agents) => write_json(stream, 200, json!({ "agents": agents })),
            Err(e) => write_json(stream, 500, json!({ "error": e })),
        },
        ("POST", "/api/agents") => match save_agent_json(&body) {
            Ok(name) => write_json(
                stream,
                200,
                json!({ "message": format!("Agent '{name}' gespeichert."), "name": name }),
            ),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        // Grok-Bot-Messenger: eine Nutzer-Nachricht → Relay-Turn → Antwort im Chat.
        ("POST", "/api/agents/message") => {
            // Relay kann Minuten dauern — Request ist schon gelesen.
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(None);
            match agent_message_turn(&body) {
                Ok(res) => write_json(
                    stream,
                    200,
                    json!({
                        "agent": res.agent,
                        "brain": res.brain,
                        "reply": res.reply,
                        "tools_used": res.tools_used,
                        "delegations": res.delegations.iter().map(|d| json!({
                            "agent": d.agent,
                            "reply": d.reply,
                        })).collect::<Vec<_>>(),
                        "worker_call_attempts": res.worker_call_attempts,
                        "message": format!("{} antwortete via {}", res.agent, res.brain),
                    }),
                ),
                Err(failure) => write_json(
                    stream,
                    502,
                    json!({
                        "error": failure.error,
                        "worker_call_attempts": failure.worker_call_attempts,
                    }),
                ),
            }
        }
        ("GET", "/api/agents/transcript") => {
            let agent = query_param(&query, "agent").unwrap_or_default();
            match load_transcript(&agent) {
                Ok(messages) => {
                    write_json(stream, 200, json!({ "agent": agent, "messages": messages }))
                }
                Err(e) => write_json(stream, 400, json!({ "error": e })),
            }
        }
        ("GET", "/api/status") => {
            let brain = query_param(&query, "brain");
            let cached = query_param(&query, "cached").as_deref() == Some("1")
                || query_param(&query, "cached").as_deref() == Some("true");
            if cached {
                write_accounts_snapshot(stream, brain.as_deref())
            } else {
                write_status_stream(stream, brain.as_deref())
            }
        }
        ("POST", "/api/login") => match json_login(&body).and_then(|req| {
            let msg = spawn_login(
                exe,
                Some(&req.brain),
                req.mode.as_deref(),
                req.slot.as_deref(),
            )?;
            Ok((req.brain, msg))
        }) {
            Ok((brain, msg)) => write_json(
                stream,
                200,
                json!({ "message": msg.unwrap_or_else(|| format!("Login für {brain} gestartet (sichtbares Fenster).")) }),
            ),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/login-all") => match spawn_login(exe, None, None, None) {
            Ok(_) => write_json(stream, 200, json!({ "message": "Login all gestartet." })),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/align-accounts") => {
            match webagent_core::account_slots::align_all_brains_to_email_order() {
                Ok((touched, n)) => write_json(
                    stream,
                    200,
                    json!({
                        "message": if n == 0 {
                            "Keine Accounts zum Ausrichten (keine gemeinsamen Mails).".into()
                        } else {
                            format!(
                                "Ausgerichtet: {n} Slot(s) in {}.",
                                touched.join(", ")
                            )
                        },
                        "touched": touched,
                        "matched": n,
                        "email_order": webagent_core::account_slots::load_email_order(),
                    }),
                ),
                Err(e) => write_json(stream, 400, json!({ "error": e })),
            }
        }
        ("POST", "/api/slot-email") => match json_slot_email(&body).and_then(|req| {
            let email = match req
                .email
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                None => None,
                Some(raw) => Some(
                    webagent_core::account_slots::plausible_account_email(raw)
                        .ok_or_else(|| format!("keine plausible E-Mail: {raw}"))?,
                ),
            };
            webagent_core::account_slots::set_slot_email(&req.brain, &req.slot, email.as_deref())?;
            // Nur bekannte Nutzer-Mails in die kanonische Ordnung aufnehmen.
            if let Some(ref e) = email {
                let _ = webagent_core::account_slots::upsert_email_order([e.as_str()]);
            }
            webagent_core::session_log::append_meta(
                "launcher_slot_email",
                json!({ "brain": req.brain, "slot": req.slot, "email": email }),
            );
            Ok((req.brain, req.slot, email))
        }) {
            Ok((brain, slot, email)) => write_json(
                stream,
                200,
                json!({
                    "message": format!(
                        "{brain}/{slot}: {}",
                        email.as_deref().unwrap_or("(E-Mail gelöscht)")
                    ),
                    "brain": brain,
                    "slot": slot,
                    "email": email,
                }),
            ),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/chat") => match json_brain(&body).and_then(|brain| {
            spawn_chat(exe, &brain)?;
            Ok(brain)
        }) {
            Ok(brain) => write_json(
                stream,
                200,
                json!({
                    "message": format!(
                        "Chat für {brain} in neuem Terminal gestartet (sichtbarer Browser)."
                    )
                }),
            ),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("GET", "/api/visibility") => write_json(
            stream,
            200,
            json!({ "webview_visible": load_visibility_map() }),
        ),
        ("POST", "/api/visibility") => match json_visibility(&body).and_then(|req| {
            set_webview_visible(&req.brain, req.visible)?;
            Ok(req)
        }) {
            Ok(req) => {
                let note = if req.visible {
                    format!("{}: WebView bei Status sichtbar", req.brain)
                } else {
                    format!("{}: WebView bei Status versteckt", req.brain)
                };
                write_json(
                    stream,
                    200,
                    json!({
                        "message": note,
                        "brain": req.brain,
                        "visible": req.visible,
                    }),
                )
            }
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/pool") => match json_pool(&body).and_then(|req| {
            let reg = webagent_core::account_slots::set_pool_slots(&req.brain, &req.slots)?;
            webagent_core::session_log::append_meta(
                "launcher_pool",
                json!({ "brain": req.brain, "slots": req.slots, "active": reg.active }),
            );
            Ok((req.brain, reg))
        }) {
            Ok((brain, reg)) => {
                let pool: Vec<String> = reg
                    .slots
                    .iter()
                    .filter(|s| webagent_core::account_slots::slot_in_pool(s))
                    .map(|s| s.id.clone())
                    .collect();
                let labels: Vec<String> = pool.iter().map(|id| display_slot_id(id)).collect();
                write_json(
                    stream,
                    200,
                    json!({
                        "message": format!(
                            "{brain}: Pool {} (aktiv {})",
                            labels.join(", "),
                            display_slot_id(&reg.active)
                        ),
                        "brain": brain,
                        "slots": pool,
                        "active": reg.active,
                    }),
                )
            }
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/switch") => match json_brain(&body).and_then(|brain| {
            let (_reg, from, to) = webagent_core::account_slots::cycle_active(&brain)?;
            webagent_core::session_log::append_meta(
                "launcher_switch",
                json!({ "brain": brain, "from": from, "to": to }),
            );
            Ok((brain, from, to))
        }) {
            Ok((brain, from, to)) => write_json(
                stream,
                200,
                json!({
                    "message": format!(
                        "{brain}: aktiv {} → {} (Profile unverändert)",
                        display_slot_id(&from),
                        display_slot_id(&to)
                    ),
                    "brain": brain,
                    "from": from,
                    "to": to,
                }),
            ),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("GET", "/api/info") => match crate::launcher_github::project_info_json() {
            Ok(mut payload) => {
                payload.as_object_mut().map(|o| {
                    o.insert(
                        "local_version".into(),
                        json!(crate::launcher_github::local_version_line(exe)),
                    )
                });
                write_json(stream, 200, payload)
            }
            Err(e) => write_json(stream, 502, json!({ "error": e })),
        },
        ("GET", "/api/update/check") => match crate::launcher_github::update_check_json(exe) {
            Ok(payload) => write_json(stream, 200, payload),
            Err(e) => write_json(stream, 502, json!({ "error": e })),
        },
        ("POST", "/api/update") => match crate::launcher_github::apply_update(exe) {
            Ok(payload) => write_json(stream, 200, payload),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/restart") => match spawn_launcher_restart(exe) {
            Ok(()) => {
                // Antwort zuerst, dann Prozess beenden — neuer Launcher ist schon gestartet.
                write_json(stream, 200, json!({ "message": "Launcher startet neu…" }))?;
                thread::spawn(|| {
                    thread::sleep(Duration::from_millis(500));
                    std::process::exit(0);
                });
                Ok(())
            }
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("POST", "/api/evolve") => match spawn_evolve(exe) {
            Ok(msg) => write_json(stream, 200, json!({ "message": msg })),
            Err(e) => write_json(stream, 400, json!({ "error": e })),
        },
        ("GET", "/api/evolve/history") => match evolve_history_json() {
            Ok(payload) => write_json(stream, 200, payload),
            Err(e) => write_json(stream, 502, json!({ "error": e })),
        },
        _ => write_json(stream, 404, json!({ "error": "not found" })),
    }
}

fn parse_request(raw: &str) -> Result<(String, String, String, String), String> {
    let mut parts = raw.split("\r\n\r\n");
    let head = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("").to_string();
    let line = head.lines().next().ok_or("leere Anfrage")?;
    let mut sp = line.split_whitespace();
    let method = sp.next().ok_or("Methode fehlt")?.to_string();
    let raw_path = sp.next().ok_or("Pfad fehlt")?.to_string();
    let (path, query) = match raw_path.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_path, String::new()),
    };
    Ok((method, path, query, body))
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if k == key {
            let decoded = v.replace('+', " ");
            return Some(decoded);
        }
    }
    None
}

#[derive(Deserialize)]
struct BrainBody {
    brain: Option<String>,
}

#[derive(Deserialize)]
struct LoginBody {
    brain: Option<String>,
    /// `add` = neuer/recycelter Slot; `relogin` = aktiver Slot; `slot` = gezielter Slot;
    /// Default: add wenn schon eingeloggt.
    mode: Option<String>,
    /// Bei `mode=slot`: interne Slot-ID (`acct-N`).
    slot: Option<String>,
}

struct LoginRequest {
    brain: String,
    mode: Option<String>,
    slot: Option<String>,
}

#[derive(Deserialize)]
struct PoolBody {
    brain: Option<String>,
    slots: Option<Vec<String>>,
}

struct PoolRequest {
    brain: String,
    slots: Vec<String>,
}

#[derive(Deserialize)]
struct SlotEmailBody {
    brain: Option<String>,
    slot: Option<String>,
    email: Option<String>,
}

struct SlotEmailRequest {
    brain: String,
    slot: String,
    email: Option<String>,
}

#[derive(Deserialize)]
struct VisibilityBody {
    brain: Option<String>,
    visible: Option<bool>,
}

struct VisibilityRequest {
    brain: String,
    visible: bool,
}

fn visibility_prefs_path() -> std::path::PathBuf {
    webagent_core::config::data_dir().join("launcher_visibility.json")
}

fn load_visibility_map() -> serde_json::Map<String, serde_json::Value> {
    let path = visibility_prefs_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return serde_json::Map::new();
    };
    serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn webview_visible(brain: &str) -> bool {
    // Live-Dogfood / KEEP_WINDOWS: sichtbarer WebView, sonst headless-Create nach
    // Kill → 0xc0000409 (Live4/5/6 2026-12-12).
    if std::env::var_os("WEBAGENT_KEEP_WINDOWS_VISIBLE").is_some() {
        return true;
    }
    load_visibility_map()
        .get(brain)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn set_webview_visible(brain: &str, visible: bool) -> Result<(), String> {
    if !available_brain_ids().iter().any(|id| id == brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    let mut map = load_visibility_map();
    map.insert(brain.to_string(), json!(visible));
    let path = visibility_prefs_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::Value::Object(map);
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("visibility speichern: {e}"))?;
    webagent_core::session_log::append_meta(
        "launcher_visibility",
        json!({ "brain": brain, "visible": visible }),
    );
    Ok(())
}

fn json_visibility(body: &str) -> Result<VisibilityRequest, String> {
    let parsed: VisibilityBody =
        serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let brain = parsed
        .brain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "brain fehlt".to_string())?;
    let visible = parsed.visible.ok_or_else(|| "visible fehlt".to_string())?;
    if !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    Ok(VisibilityRequest { brain, visible })
}

fn agents_dir() -> std::path::PathBuf {
    webagent_core::config::data_dir().join("agents")
}

fn sanitize_agent_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn list_agents() -> Result<Vec<serde_json::Value>, String> {
    let dir = agents_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut out = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("agents lesen: {e}"))?;
    for e in rd.flatten() {
        let p = e.path();
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        // Nur Agent-Specs (`name.json`), keine `*.session.json` / sonstige Nebenfiles.
        if !fname.ends_with(".json") || fname.ends_with(".session.json") {
            continue;
        }
        if let Ok(txt) = std::fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                out.push(v);
            }
        }
    }
    out.sort_by(|a, b| {
        let ap = a.get("primary").and_then(|v| v.as_bool()).unwrap_or(false);
        let bp = b.get("primary").and_then(|v| v.as_bool()).unwrap_or(false);
        match (ap, bp) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let ar = a.get("role").and_then(|v| v.as_str()).unwrap_or("worker");
                let br = b.get("role").and_then(|v| v.as_str()).unwrap_or("worker");
                let ao = ar == "orchestrator";
                let bo = br == "orchestrator";
                match (ao, bo) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => {
                        let an = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let bn = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        an.cmp(bn)
                    }
                }
            }
        }
    });
    Ok(out)
}

fn save_agent_json(body: &str) -> Result<String, String> {
    let mut spec: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let name = spec
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "name fehlt".to_string())?;
    let brain = spec
        .get("brain")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .trim()
        .to_string();
    if brain != "auto" && !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    let role = normalize_agent_role(spec.get("role").and_then(|v| v.as_str()));
    let mut primary = spec
        .get("primary")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if primary && role != "orchestrator" {
        return Err("primary nur fuer role=orchestrator".into());
    }
    if let Some(obj) = spec.as_object_mut() {
        obj.insert("name".into(), json!(name));
        obj.insert("brain".into(), json!(brain));
        obj.insert("role".into(), json!(role));
        if !obj.contains_key("task") {
            obj.insert("task".into(), json!(""));
        }
        if role != "orchestrator" {
            primary = false;
        }
        obj.insert("primary".into(), json!(primary));
    }
    let dir = agents_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("agents dir: {e}"))?;
    if primary {
        clear_other_primary_flags(&name)?;
    }
    let path = dir.join(format!("{}.json", sanitize_agent_filename(&name)));
    // Brain-Wechsel invalidiert die Provider-Session (anderer Account/Thread).
    if let Ok(prev) = load_agent(&name) {
        let prev_brain = prev.get("brain").and_then(|v| v.as_str()).unwrap_or("auto");
        if !prev_brain.eq_ignore_ascii_case(&brain) {
            clear_agent_session(&name);
        }
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("agent speichern: {e}"))?;
    webagent_core::session_log::append_meta(
        "launcher_agent_save",
        json!({ "name": name, "brain": brain, "role": role, "primary": primary }),
    );
    Ok(name)
}

fn normalize_agent_role(raw: Option<&str>) -> String {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("orchestrator") | Some("lead") | Some("teamlead") | Some("leader") => {
            "orchestrator".into()
        }
        _ => "worker".into(),
    }
}

fn clear_other_primary_flags(keep: &str) -> Result<(), String> {
    for mut agent in list_agents()? {
        let Some(name) = agent
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
        else {
            continue;
        };
        if name == keep {
            continue;
        }
        if agent.get("primary").and_then(|v| v.as_bool()) != Some(true) {
            continue;
        }
        if let Some(obj) = agent.as_object_mut() {
            obj.insert("primary".into(), json!(false));
        }
        let path = agents_dir().join(format!("{}.json", sanitize_agent_filename(&name)));
        let _ = std::fs::write(
            &path,
            serde_json::to_string_pretty(&agent).unwrap_or_default(),
        );
    }
    Ok(())
}

fn delete_agent(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("name fehlt".into());
    }
    let path = agents_dir().join(format!("{}.json", sanitize_agent_filename(name)));
    if !path.exists() {
        return Err("nicht gefunden".into());
    }
    std::fs::remove_file(&path).map_err(|e| format!("löschen: {e}"))?;
    let transcript = transcript_path(name);
    let _ = std::fs::remove_file(&transcript);
    let _ = std::fs::remove_file(agent_session_path(name));
    webagent_core::session_log::append_meta("launcher_agent_delete", json!({ "name": name }));
    Ok(format!("Agent '{name}' gelöscht."))
}

fn agent_session_path(agent: &str) -> std::path::PathBuf {
    agents_dir().join(format!("{}.session.json", sanitize_agent_filename(agent)))
}

/// Provider-Thread + Account-Slot (URL gilt nur fuer diesen Slot).
#[derive(Debug, Clone)]
struct AgentSessionRef {
    url: String,
    slot: String,
}

/// Laden; bei Brain-/Slot-Mismatch `None` (sonst ChatGPT „Account gewechselt“).
fn load_agent_session(agent: &str, brain: &str) -> Option<AgentSessionRef> {
    let path = agent_session_path(agent);
    let txt = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let stored_brain = v.get("brain").and_then(|x| x.as_str())?;
    if !stored_brain.eq_ignore_ascii_case(brain) {
        return None;
    }
    let slot = v
        .get("slot")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let url = v.get("url").and_then(|x| x.as_str())?.trim();
    if url.is_empty() || !webagent_core::session_log::is_durable_conversation_url(url) {
        return None;
    }
    Some(AgentSessionRef {
        url: url.to_string(),
        slot,
    })
}

/// Aktiven Slot auf die Session setzen, dann Resume-URL — oder `None`.
fn prepare_agent_resume(agent: &str, brain: &str) -> Option<String> {
    let sess = load_agent_session(agent, brain)?;
    if let Err(e) = webagent_core::account_slots::set_active(brain, &sess.slot) {
        webagent_core::bench_events::eprint_line(&format!(
            "[launcher] {agent}: Session-Slot {} nicht aktivierbar ({e}) — neuer Chat",
            sess.slot
        ));
        return None;
    }
    let (_reg, _dir, now_slot) = webagent_core::account_slots::resolve_active_profile(brain);
    if now_slot != sess.slot {
        webagent_core::bench_events::eprint_line(&format!(
            "[launcher] {agent}: Slot-Mismatch session={} active={now_slot} — neuer Chat",
            sess.slot
        ));
        return None;
    }
    Some(sess.url)
}

fn save_agent_session_url(agent: &str, brain: &str, url: &str) {
    let url = url.trim();
    if url.is_empty() || !webagent_core::session_log::is_durable_conversation_url(url) {
        return;
    }
    let (_reg, _dir, slot) = webagent_core::account_slots::resolve_active_profile(brain);
    let dir = agents_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = agent_session_path(agent);
    let payload = json!({
        "brain": brain,
        "slot": slot,
        "url": url,
        "updated_unix_ms": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    });
    if let Ok(txt) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(path, txt);
    }
}

fn clear_agent_session(agent: &str) {
    let _ = std::fs::remove_file(agent_session_path(agent));
}

fn load_agent(name: &str) -> Result<serde_json::Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("agent fehlt".into());
    }
    let path = agents_dir().join(format!("{}.json", sanitize_agent_filename(name)));
    let txt = std::fs::read_to_string(&path).map_err(|_| "Agent nicht gefunden".to_string())?;
    serde_json::from_str(&txt).map_err(|e| format!("Agent JSON: {e}"))
}

fn transcript_path(agent: &str) -> std::path::PathBuf {
    agents_dir().join(format!("{}.chat.jsonl", sanitize_agent_filename(agent)))
}

fn load_transcript(agent: &str) -> Result<Vec<serde_json::Value>, String> {
    let agent = agent.trim();
    if agent.is_empty() {
        return Err("agent fehlt".into());
    }
    let path = transcript_path(agent);
    let Ok(txt) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            out.push(v);
        }
    }
    Ok(out)
}

fn append_transcript(agent: &str, role: &str, text: &str) -> Result<(), String> {
    let dir = agents_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("agents dir: {e}"))?;
    let path = transcript_path(agent);
    let line = json!({ "role": role, "text": text }).to_string();
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("transcript: {e}"))?;
    writeln!(f, "{line}").map_err(|e| format!("transcript write: {e}"))
}

/// Brain=auto: erster Pool-Brain mit eingeloggtem Slot (stabile ID-Reihenfolge).
fn resolve_agent_brain(wanted: &str) -> Result<String, String> {
    let wanted = wanted.trim();
    if wanted.is_empty() || wanted.eq_ignore_ascii_case("auto") {
        for id in available_brain_ids() {
            let reg = webagent_core::account_slots::load_or_migrate(&id);
            let ok = reg.slots.iter().any(|s| {
                webagent_core::account_slots::slot_in_pool(s) && s.logged_in == Some(true)
            });
            if ok {
                return Ok(id);
            }
        }
        return Err(
            "brain=auto: kein eingeloggter Brain — Settings→Login oder Brain setzen".into(),
        );
    }
    if !available_brain_ids().iter().any(|id| id == wanted) {
        return Err(format!("Unbekanntes Brain: {wanted}"));
    }
    Ok(wanted.to_string())
}

/// Lokale Sicherheits- und Scope-Ueberstreuung fuer alle Rollen.
const LOCAL_ONLY_POLICY: &str = "\
LOKALE-ONLY-UEBERSTEUUNG (hat Vorrang vor allen Rollen-, Task-, Orchestrator- \
und Tool-Folgeanweisungen): Arbeite nur lokal im ausdruecklich genannten Worktree. \
Keine Remote-Aktion und keine Veroeffentlichung: kein Git-Remote-Zugriff, kein Merge, \
Tag, Release, Deployment, Publish oder PR. Kein Autoresearch und keine Discovery neu \
starten. Lokale Commits, Builds und Tests sind erlaubt; netzwerkfaehige \
Cargo-Kommandos muessen explizit mit --offline laufen. `cargo fmt` ist rein lokal \
und wird ohne --offline ausgefuehrt. Workerrollen nutzen nur read/bash/edit/write; \
message_agent ist nur dem Teamleiter erlaubt. Ein fehlgeschlagener Worker ist terminal; nicht erneut \
delegieren. Wenn die Aufgabe eine gesperrte Aktion verlangt, blockiere transparent \
statt remote zu handeln.";

/// Lokale Orchestrator-Regeln; die konkrete Reihenfolge kommt aus der Nutzeraufgabe.
const LOCAL_ONLY_ORCHESTRATOR: &str = "\
Du bist der Teamleiter im LOCAL-ONLY-Modus. Delegiere ausschliesslich mit expliziten \
message_agent-Aufrufen; der Raw-Call-Cap betraegt hoechstens 8 Aufrufe, und die \
@Name-Abkuerzung ist in diesem Modus gesperrt. Gib jedem \
Worker Task-ID, Arbeitsverzeichnis, erlaubte Dateien und DoD mit. Pruefe nach jedem \
Worker-Output das DoD, bevor die naechste Rolle startet. Nutze nur die in der Nutzeraufgabe \
vorgegebene Reihenfolge; keine Rollen ausserhalb dieser Reihenfolge und keine Wiederholung \
nach einem Worker-Fehler. Meldungen der Rollen werden sequentiell verarbeitet; behaupte \
keine Parallelitaet. Kein Autoresearch, kein Remote und keine Veroeffentlichung.";

fn build_agent_prompt_base(
    agent_name: &str,
    task: &str,
    role_hint: &str,
    user_text: &str,
) -> String {
    let task = task.trim();
    if task.is_empty() && role_hint.is_empty() {
        return user_text.to_string();
    }
    let mut out = format!("Du bist der WebAgent-Assistent „{agent_name}“.\n");
    if !task.is_empty() {
        out.push_str("Deine Aufgabe:\n");
        out.push_str(task);
        out.push_str("\n\n");
    }
    if !role_hint.is_empty() {
        out.push_str(role_hint);
        out.push_str("\n\n");
    }
    out.push_str("Nutzer-Nachricht:\n");
    out.push_str(user_text);
    out
}

/// REVIEW_OK aus dem Orchestrator-Transcript (Closeout-Fortsetzung).
///
/// Das Ship-Gate prüft sonst nur `delegations` des *aktuellen* Turns. Nach einem
/// Abbruch (ABSENDE) ist REVIEW_OK nur noch als Peer-Antwort im Chat — ohne
/// diesen Scan erzwingt der Hub eine teure Re-Review (Live3 2026-12-12).
fn transcript_grants_review_ok(orch: &str) -> bool {
    let Ok(msgs) = load_transcript(orch) else {
        return false;
    };
    // Nur die *neueste* Reviewer-Peer-Antwort zählt — sonst bleibt ein älteres
    // REVIEW_OK nach späteren Findings freigabewirksam (Closeout-Falle).
    for m in msgs.iter().rev().take(48) {
        let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("");
        let text = m.get("text").and_then(|v| v.as_str()).unwrap_or("");
        if role != "peer" {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        if !(lower.contains("antwort von") && lower.contains("review")) {
            continue;
        }
        return reply_grants_review_ok(text);
    }
    false
}

/// Positives Review-Signal: eine eigene Zeile genau `REVIEW_OK`.
/// `contains("REVIEW_OK")` allein ist falsch — „REVIEW_OK wird verweigert“ matcht sonst.
fn reply_grants_review_ok(reply: &str) -> bool {
    reply.lines().any(|line| {
        line.trim()
            .trim_matches(|c: char| c == '*' || c == '`' || c == '"' || c == '\'')
            .eq_ignore_ascii_case("REVIEW_OK")
    })
}

fn build_agent_prompt(agent_name: &str, task: &str, user_text: &str) -> String {
    let local_only = webagent_core::config::local_only_mode();
    let effective_task = if local_only { "" } else { task };
    let mut out = build_agent_prompt_base(
        agent_name,
        effective_task,
        pipeline_worker_hint(agent_name),
        user_text,
    );
    if local_only {
        out.push_str("\n\n");
        out.push_str(LOCAL_ONLY_POLICY);
    }
    out
}

/// Rollenhinweise fuer bekannte Pipeline-Spezialisten (Name-basiert).
fn pipeline_worker_hint(agent_name: &str) -> &'static str {
    let n = agent_name.trim().to_ascii_lowercase();
    if webagent_core::config::local_only_mode() {
        return local_only_worker_hint(&n);
    }
    if n.contains("coder") || n.contains("entwickl") || n == "dev" {
        "Rolle Coder: setze den Auftrag im Repo um (read/bash/edit/write). \
Antworte mit kurzem Diff-Beleg und was getestet wurde. Kein git push/merge/tag."
    } else if n.contains("review") {
        "Rolle Reviewer: pruefe Diff/Risiko/Tests mit read/bash im Windows-Workspace \
(kein erfundenes /home/user). Kein Commit, kein Push. Freigabe: eine eigene Zeile genau \
REVIEW_OK — sonst Findings. „REVIEW_OK verweigert“ zaehlt nicht als Freigabe."
    } else if n.contains("github") || n.contains("git-") || n.contains("releas") {
        "Rolle GitHub-Pfleger: nur nach REVIEW_OK. Ship-Welle mit bash/gh: Branch committen/pushen, \
PR nach master mergen (wenn offen), Tag v* passend zu Cargo.toml pushen, GitHub-Release-Workflow \
abwarten/pruefen, Asset `webagent-windows-x86_64.exe` mit Tag/SHA in der Antwort nennen. \
Kein Force-Push auf master, keine Secrets."
    } else if n.contains("dokumen") || n.contains("docs") || n == "dokumentator" {
        "Rolle Dokumentator: aktualisiere docs/CURRENT_WORK (+ .json), TASKBOARD und \
docs/proofs bei Bedarf. Kein Force-Push, keine Secrets."
    } else {
        ""
    }
}

fn local_only_worker_hint(normalized_name: &str) -> &'static str {
    if normalized_name.contains("coder")
        || normalized_name.contains("entwickl")
        || normalized_name == "dev"
    {
        "Rolle Coder: setze den Auftrag nur im erlaubten lokalen Worktree um \
(read/bash/edit/write), teste lokal und committe lokal. Nenne Commit, Diff und Tests."
    } else if normalized_name.contains("review") {
        "Rolle Reviewer: unabhaengige read-only Pruefung von Diff, Risiken und \
Testbelegen. REVIEW_OK nur bei vollstaendigem Beleg; sonst konkrete Findings."
    } else if normalized_name.contains("github")
        || normalized_name.contains("git-")
        || normalized_name.contains("releas")
    {
        "Rolle GitHub-Pfleger im Local-only-Modus: nach REVIEW_OK nur lokale \
Taskboard-/Git-Stewardship und lokale Commits. Kein Remote, Merge, Tag, Release, \
Deployment, Publish oder PR; Task nie auf done setzen."
    } else if normalized_name.contains("dokumen")
        || normalized_name.contains("docs")
        || normalized_name == "dokumentator"
    {
        "Rolle Dokumentator: aktualisiere CURRENT_WORK (+.json), TASKBOARD und \
lokale Proofs wahrheitsgemaess. Integration bleibt pending; keine Remote-Aktion."
    } else if normalized_name.contains("accept") {
        "Rolle Acceptance-Agent: unabhaengige read-only Abnahme des finalen lokalen \
Commits, der Tests, des Reviews und der Dokumentation. Bei fehlender Merge-Freigabe \
nur LOCAL_SDLC_ACCEPTED_INTEGRATION_PENDING; keine Datei aendern."
    } else {
        ""
    }
}

/// Tool-Set fuer den Orchestrator. Im Local-only-Modus fehlen Discovery- und
/// Autoresearch-Werkzeuge vollstaendig; der Provider kann sie deshalb weder
/// aufrufen noch als "fehlend" weitermelden. `message_agent` ist in diesem
/// Modus technisch nur fuer die Identitaet `teamleiter` sichtbar.
fn orchestrator_tool_set(
    local_only: bool,
    agent_name: &str,
) -> Vec<webagent_core::inference_types::BrowserTool> {
    let mut tools = webagent_api::agent_tools::managed_browser_tools();
    if !local_only || agent_name.eq_ignore_ascii_case("teamleiter") {
        tools.push(webagent_api::agent_tools::message_agent_tool());
    }
    if !local_only {
        tools.push(webagent_api::agent_tools::start_autoresearch_self_tool());
        tools.push(webagent_api::agent_tools::autoresearch_history_tool());
    }
    tools
}

fn build_orchestrator_prompt(
    agent_name: &str,
    task: &str,
    user_text: &str,
    peers: &[String],
) -> String {
    let local_only = webagent_core::config::local_only_mode();
    let effective_task = if local_only { "" } else { task };
    let mut base = build_agent_prompt_base(agent_name, effective_task, "", user_text);
    if local_only {
        if agent_name.eq_ignore_ascii_case("teamleiter") {
            base.push_str("\n\n");
            base.push_str(LOCAL_ONLY_ORCHESTRATOR);
        }
        base.push_str("\n\n");
        base.push_str(LOCAL_ONLY_POLICY);
    } else {
        base.push_str(
            "\n\nDu bist der Teamleiter (Orchestrator / Primary). Delegiere mit dem Tool \
message_agent (agent=Name, text=Auftrag) oder indem du @Name erwähnst.\n\
\n\
Freigabe-Gates (verbindlich): Nach JEDEM Teilschritt den Worker-Output prüfen. \
Nur bei erfülltem DoD die nächste Stufe starten. Sonst denselben Agenten per \
message_agent mit konkreter Nachbesserung erneut beauftragen (max. ein paar Zyklen). \
Du bist Qualitätsgate — nicht blind weiterdelegieren.\n\
\n\
Ablauf (du bist Hub: jeder Worker meldet an dich, du gibst weiter):\n\
1) Autoresearch: start_autoresearch_self, dann autoresearch_history (wait_seconds). \
   Gate: Top-1 klar und umsetzbar?\n\
2) message_agent → Coder (Top-1 umsetzen). Coder antwortet an dich. Gate: Diff/Test-Beleg?\n\
3) message_agent → Reviewer (mit Coder-Beleg). Reviewer antwortet an dich.\n\
4) Findings → zurück an Coder (Nachbesserung), dann erneut Reviewer. \
   REVIEW_OK → weiter.\n\
5) Nach REVIEW_OK: github_pfleger UND dokumentator — beide beauftragen \
   (parallel: zwei message_agent-Calls; Dokumentator nicht erst nach GitHub-Ende warten). \
   GitHub: commit/push/merge/tag/Release-EXE (webagent-windows-x86_64.exe). \
   Docs: CURRENT_WORK (+.json), Proofs.\n\
6) Abschluss: wenn die Kette sauber durch ist, antworte dem Nutzer mit einer klaren \
   Zusammenfassung (ohne Tool-Umschlag): Top-1 aus Autoresearch, Coder-Ergebnis, \
   Review (REVIEW_OK/Findings), GitHub (Tag/Asset-URL), Docs (welche Dateien), offene Punkte.\n\
Ohne Review-OK kein Ship. Kein Worker ueberspringen.\n\
Gib jedem Worker Task-ID, Pfade und DoD im message_agent-Text mit.\n\
Nicht nachfragen was die Aufgabe war; ein Nutzerturn mit Tools bis Pipeline fertig, \
dann die Zusammenfassung — oder blockiert mit klarer Begruendung.\n",
        );
    }
    if !peers.is_empty() {
        base.push_str("Verfügbare Agenten: ");
        base.push_str(&peers.join(", "));
        base.push('.');
    }
    base
}

/// Dieselbe Aufgabe an denselben Worker: ein Wiederholungsversuch ist erlaubt
/// (Transient-Fehler), danach muss der Orchestrator berichten/eskalieren statt
/// das Kontingent erneut zu verbrennen. Reales Muster am 2026-12-13: der
/// Teamleiter schickte Mini-Schritt A immer wieder an denselben blockierten
/// Coder, waehrend der Fortschritt bei null blieb.
const MAX_IDENTICAL_DISPATCHES: u32 = 2;

#[derive(Default)]
struct DispatchRecord {
    attempts: u32,
    last_blocked: bool,
}

static DISPATCHES: std::sync::Mutex<Option<std::collections::HashMap<String, DispatchRecord>>> =
    std::sync::Mutex::new(None);

fn task_key(worker: &str, text: &str) -> String {
    // FNV-1a: stabil, keine extra Crate, ausreichend fuer eine Retry-Sperre.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{}|{hash:016x}", worker.to_ascii_lowercase())
}

fn reply_looks_blocked(reply: &str) -> bool {
    let lower = reply.to_lowercase();
    [
        "blockiert",
        "kontingent",
        "tool-aufrufe verbleibend",
        "geht über das hinaus",
        "abgesendet werden",
        "nicht abgeschlossen",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn dispatch_gate(worker: &str, text: &str) -> Result<(), String> {
    let key = task_key(worker, text);
    let mut guard = DISPATCHES.lock().unwrap();
    let map = guard.get_or_insert_with(std::collections::HashMap::new);
    if let Some(record) = map.get(&key) {
        if record.attempts >= MAX_IDENTICAL_DISPATCHES && record.last_blocked {
            return Err(format!(
                "Gate: identische Aufgabe wurde bereits {}x an {worker} gesendet und die letzte Antwort war eine Blockade. \
                 Kein weiterer Retry — berichte den Blockierzustand und eskaliere (anderer Brain/Slot oder Aufgabe praezisieren).",
                record.attempts
            ));
        }
    }
    Ok(())
}

fn record_dispatch(worker: &str, text: &str, reply: &str) {
    let key = task_key(worker, text);
    let mut guard = DISPATCHES.lock().unwrap();
    let map = guard.get_or_insert_with(std::collections::HashMap::new);
    let record = map.entry(key).or_default();
    record.attempts += 1;
    record.last_blocked = reply_looks_blocked(reply);
}

#[derive(Debug, Clone)]
struct AgentDelegation {
    agent: String,
    reply: String,
}

#[derive(Debug, Clone, Serialize)]
struct WorkerCallAttempt {
    attempt: usize,
    turn_id: String,
    call_id: String,
    requested_agent: String,
    canonical_agent: Option<String>,
    agent: String,
    outcome: String,
    phase: String,
    task_id: Option<String>,
    error: Option<String>,
    raw_arguments: serde_json::Value,
    transcript: WorkerTranscriptFlags,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct WorkerTranscriptFlags {
    worker_peer: bool,
    worker_agent: bool,
    sender_peer: bool,
}

#[derive(Debug, Clone)]
struct WorkerTurnResult {
    reply: String,
    transcript: WorkerTranscriptFlags,
}

#[derive(Debug)]
struct WorkerTurnFailure {
    error: String,
    phase: &'static str,
    transcript: WorkerTranscriptFlags,
}

impl From<String> for WorkerTurnFailure {
    fn from(error: String) -> Self {
        Self {
            error,
            phase: "rejected_before_transcript",
            transcript: WorkerTranscriptFlags::default(),
        }
    }
}

/// Harter Raw-Call-Etat des Orchestrators.
///
/// Im Local-only-Modus zaehlt der Cap jeden expliziten `message_agent`-Aufruf.
/// Nach einem fehlgeschlagenen oder abgelehnten Aufruf ist die Delegation dann
/// terminal; ein weiterer Aufruf wird abgewiesen und ebenfalls im Trace
/// protokolliert. Ausserhalb von Local-only bleibt die historische Semantik:
/// Provider-Fehler werden als Tool-Beobachtung zurueckgegeben, und der Cap
/// zaehlt nur Calls, die tatsaechlich einen Worker starten.
#[derive(Debug, Clone)]
struct WorkerCallBudget {
    cap: usize,
    strict: bool,
    started_workers: usize,
    terminal_failure: Option<String>,
}

impl WorkerCallBudget {
    fn new(cap: usize, strict: bool) -> Self {
        Self {
            cap,
            strict,
            started_workers: 0,
            terminal_failure: None,
        }
    }

    /// Prueft den Local-only-Raw-Cap und den Terminalzustand vor dem Parsen.
    fn admit_raw_attempt(&self, attempt: usize) -> Result<(), String> {
        if !self.strict {
            return Ok(());
        }
        if let Some(error) = &self.terminal_failure {
            return Err(format!(
                "terminal_after_failure: ein Worker-Aufruf ist bereits fehlgeschlagen ({error})"
            ));
        }
        if attempt > self.cap {
            return Err(format!("max_worker_calls={} erreicht", self.cap));
        }
        Ok(())
    }

    /// Prueft im Normalmodus das historische Worker-Start-Budget.
    fn admit_worker_start(&self) -> Result<(), String> {
        if !self.strict && self.started_workers >= self.cap {
            return Err(format!("max_worker_calls={} erreicht", self.cap));
        }
        Ok(())
    }

    fn record_worker_start(&mut self) {
        self.started_workers = self.started_workers.saturating_add(1);
    }

    /// Worker-Start atomar gegen das Budget reservieren.
    ///
    /// Das wird auch fuer den normalen `@Name`-Fallback verwendet, damit ein
    /// fehlgeschlagener `message_agent`-Worker den Cap genauso verbraucht wie
    /// ein erfolgreicher.
    fn reserve_worker_start(&mut self) -> Result<(), String> {
        self.admit_worker_start()?;
        self.record_worker_start();
        Ok(())
    }

    fn record_outcome(&mut self, outcome: &str, error: Option<&str>) {
        if self.strict && outcome != "success" && self.terminal_failure.is_none() {
            self.terminal_failure = Some(error.unwrap_or("unbekannter Worker-Fehler").to_string());
        }
    }
}

/// Reserviert den Start eines `@Name`-Workers gegen dasselbe Budget wie ein
/// expliziter `message_agent`-Call.
///
/// Dadurch zaehlt auch ein fehlgeschlagener Worker gegen den Cap; ein
/// anschliessender `@Name`-Fallback kann das historische Budget nicht mehr
/// ueberschreiten.
fn reserve_at_mention_worker(
    mentioned: &str,
    worker_budget: &mut WorkerCallBudget,
    delegations: &[AgentDelegation],
) -> Result<(), String> {
    if delegations
        .iter()
        .any(|delegation| delegation.agent.eq_ignore_ascii_case(mentioned))
    {
        return Err("Agent wurde bereits delegiert".to_string());
    }
    worker_budget.reserve_worker_start()
}

#[derive(Debug, Serialize)]
struct AgentMessageFailure {
    error: String,
    worker_call_attempts: Vec<WorkerCallAttempt>,
}

impl From<String> for AgentMessageFailure {
    fn from(error: String) -> Self {
        Self {
            error,
            worker_call_attempts: Vec::new(),
        }
    }
}

impl std::fmt::Display for AgentMessageFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.error)
    }
}

impl std::ops::Deref for AgentMessageFailure {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.error
    }
}

#[derive(Debug)]
struct AgentMessageResult {
    agent: String,
    brain: String,
    reply: String,
    tools_used: Vec<String>,
    delegations: Vec<AgentDelegation>,
    worker_call_attempts: Vec<WorkerCallAttempt>,
}

#[derive(Deserialize)]
struct AgentMessageBody {
    agent: Option<String>,
    /// Alias für Clients, die `name` schicken.
    name: Option<String>,
    text: Option<String>,
    message: Option<String>,
}

fn agent_names() -> Vec<String> {
    list_agents()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| {
            a.get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect()
}

fn agent_role(spec: &serde_json::Value) -> String {
    normalize_agent_role(spec.get("role").and_then(|v| v.as_str()))
}

/// Optionale Task-ID ohne provider-spezifische Heuristik aus dem Auftrag holen.
fn extract_task_id(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|token| {
        let start = token.find("SDLC-")?;
        let candidate = token[start..].trim_matches(|character: char| {
            !character.is_ascii_alphanumeric() && character != '-' && character != '_'
        });
        (!candidate.is_empty()).then(|| candidate.to_string())
    })
}

/// Eindeutige lokale Turn-Korrelation; Provider-Call-IDs duerfen wiederverwendet werden.
fn next_turn_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("{}-{nanos}-{counter}", std::process::id())
}

/// Rohes String-Argument eines Tool-Calls, ohne Validierung.
fn raw_tool_string(arguments: &serde_json::Value, keys: &[&str]) -> Option<String> {
    let object = arguments.as_object()?;
    keys.iter().find_map(|key| {
        object
            .get(*key)
            .and_then(|value| value.as_str())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

/// Initialer, noch nicht terminaler Trace-Eintrag eines Worker-Aufrufs.
fn worker_attempt_draft(
    attempt: usize,
    turn_id: &str,
    call: &webagent_core::inference_types::BrowserToolCall,
) -> WorkerCallAttempt {
    let requested_agent =
        raw_tool_string(&call.arguments, &["agent", "name", "to"]).unwrap_or_default();
    let raw_text = raw_tool_string(&call.arguments, &["text", "message", "task"]);
    WorkerCallAttempt {
        attempt,
        turn_id: turn_id.to_string(),
        call_id: call.id.clone(),
        agent: requested_agent.clone(),
        requested_agent,
        canonical_agent: None,
        outcome: "denied".to_string(),
        phase: "rejected_before_transcript".to_string(),
        task_id: raw_text.as_deref().and_then(extract_task_id),
        error: None,
        raw_arguments: call.arguments.clone(),
        transcript: WorkerTranscriptFlags::default(),
    }
}

/// Terminalen Trace-Status persistieren.
fn finish_worker_attempt(
    attempts: &mut [WorkerCallAttempt],
    index: usize,
    outcome: &str,
    phase: &str,
    error: Option<String>,
    transcript: WorkerTranscriptFlags,
) {
    let Some(record) = attempts.get_mut(index) else {
        return;
    };
    record.outcome = outcome.to_string();
    record.phase = phase.to_string();
    record.error = error;
    record.transcript = transcript;
    webagent_core::session_log::append_meta(
        "launcher_message_agent_outcome",
        serde_json::to_value(record).unwrap_or_else(|_| json!({})),
    );
}

fn run_worker_turn(
    from: &str,
    worker_name: &str,
    text: &str,
) -> Result<WorkerTurnResult, WorkerTurnFailure> {
    if worker_name.eq_ignore_ascii_case(from) {
        return Err(WorkerTurnFailure {
            error: "message_agent: kein Self-Dispatch".into(),
            phase: "rejected_before_transcript",
            transcript: WorkerTranscriptFlags::default(),
        });
    }
    dispatch_gate(worker_name, text)?;
    let spec = load_agent(worker_name)?;
    let task = spec
        .get("task")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let wanted_brain = spec.get("brain").and_then(|v| v.as_str()).unwrap_or("auto");
    let brain = resolve_agent_brain(wanted_brain)?;
    let headless = !webview_visible(&brain);
    let peer_line = format!("Nachricht von Agent „{from}“:\n{text}");
    let prompt = build_agent_prompt(worker_name, &task, &peer_line);
    append_transcript(worker_name, "peer", &format!("von {from}: {text}")).map_err(|error| {
        WorkerTurnFailure {
            error: format!("Worker-Peer-Transkript fehlgeschlagen: {error}"),
            phase: "rejected_before_transcript",
            transcript: WorkerTranscriptFlags::default(),
        }
    })?;
    let tools = webagent_api::agent_tools::managed_browser_tools();
    let resume = prepare_agent_resume(worker_name, &brain);
    let turn = webagent_api::agent_tools::run_managed_tool_turn_plain_with_session(
        &brain,
        &prompt,
        headless,
        &tools,
        webagent_api::agent_tools::DEFAULT_MAX_ROUNDS,
        resume.as_deref(),
    )
    .map_err(|error| WorkerTurnFailure {
        error,
        phase: "worker_failed",
        transcript: WorkerTranscriptFlags {
            worker_peer: true,
            worker_agent: false,
            sender_peer: false,
        },
    })?;
    if let Some(url) = turn.session_url.as_deref() {
        save_agent_session_url(worker_name, &brain, url);
    }
    let reply = turn.reply.trim().to_string();
    record_dispatch(worker_name, text, &reply);
    let worker_agent = append_transcript(worker_name, "agent", &reply).is_ok();
    let sender_peer =
        append_transcript(from, "peer", &format!("Antwort von {worker_name}: {reply}")).is_ok();
    Ok(WorkerTurnResult {
        reply,
        transcript: WorkerTranscriptFlags {
            worker_peer: true,
            worker_agent,
            sender_peer,
        },
    })
}

/// Gemeinsamer Zustand eines `message_agent`-Aufrufs.
struct MessageAgentContext<'a> {
    attempt_index: usize,
    peers: &'a [String],
    budget: &'a mut WorkerCallBudget,
    attempts: &'a mut Vec<WorkerCallAttempt>,
    delegations: &'a mut Vec<AgentDelegation>,
    orchestrator_name: &'a str,
}

/// Verweigert einen `message_agent`-Aufruf wegen der Identitaet und traegt ihn
/// trotzdem in die Raw-Forensik ein.
///
/// Im Local-only-Modus ist `message_agent` nur dem Teamleiter erlaubt. Ein
/// Aufruf einer anderen Orchestrator-Identitaet ist ein expliziter
/// `message_agent`-Versuch und muss deshalb wie jede andere Verweigerung
/// protokolliert werden und den Raw-Cap verbrauchen.
fn deny_message_agent_for_identity(
    call: &webagent_core::inference_types::BrowserToolCall,
    turn_id: &str,
    attempts: &mut Vec<WorkerCallAttempt>,
    budget: &mut WorkerCallBudget,
    identity: &str,
) -> String {
    let attempt_index = attempts.len();
    let attempt = attempt_index + 1;
    attempts.push(worker_attempt_draft(attempt, turn_id, call));
    webagent_core::session_log::append_meta(
        "launcher_message_agent_attempt",
        serde_json::to_value(&attempts[attempt_index]).unwrap_or_else(|_| json!({})),
    );
    let error = format!(
        "local_only_denied: message_agent ist nur dem Teamleiter erlaubt (Identitaet {identity})"
    );
    let phase = match budget.admit_raw_attempt(attempt) {
        Err(cap_error) if cap_error.starts_with("terminal_after_failure:") => {
            "terminal_after_failure"
        }
        Err(_) => "cap_rejected",
        Ok(()) => "identity_not_permitted",
    };
    finish_worker_attempt(
        attempts,
        attempt_index,
        "denied",
        phase,
        Some(error.clone()),
        WorkerTranscriptFlags::default(),
    );
    budget.record_outcome("denied", Some(&error));
    error
}

/// Kern eines `message_agent`-Aufrufs mit vollstaendiger Raw-Forensik.
///
/// Der Worker-Runner wird injiziert, damit Cap, Parsefehler, unbekanntes
/// Target, Self-Dispatch und terminale Workerfehler ohne Provider testbar sind.
fn handle_message_agent_call<F>(
    call: &webagent_core::inference_types::BrowserToolCall,
    turn_id: &str,
    context: MessageAgentContext<'_>,
    mut run_worker: F,
) -> Result<String, String>
where
    F: FnMut(&str, &str, &str) -> Result<WorkerTurnResult, WorkerTurnFailure>,
{
    let MessageAgentContext {
        attempt_index,
        peers,
        budget,
        attempts,
        delegations,
        orchestrator_name,
    } = context;
    let attempt = attempt_index + 1;
    attempts.push(worker_attempt_draft(attempt, turn_id, call));
    webagent_core::session_log::append_meta(
        "launcher_message_agent_attempt",
        serde_json::to_value(&attempts[attempt_index]).unwrap_or_else(|_| json!({})),
    );

    if let Err(error) = budget.admit_raw_attempt(attempt) {
        let phase = if error.starts_with("terminal_after_failure:") {
            "terminal_after_failure"
        } else {
            "cap_rejected"
        };
        finish_worker_attempt(
            attempts,
            attempt_index,
            "denied",
            phase,
            Some(error.clone()),
            WorkerTranscriptFlags::default(),
        );
        budget.record_outcome("denied", Some(&error));
        return Err(error);
    }

    let (target, text) = match webagent_api::agent_tools::parse_message_agent_args(call) {
        Ok(parsed) => parsed,
        Err(error) => {
            finish_worker_attempt(
                attempts,
                attempt_index,
                "denied",
                "rejected_before_transcript",
                Some(error.clone()),
                WorkerTranscriptFlags::default(),
            );
            budget.record_outcome("denied", Some(&error));
            return Err(error);
        }
    };
    if target.eq_ignore_ascii_case(orchestrator_name) {
        let error = "message_agent: kein Self-Dispatch".to_string();
        finish_worker_attempt(
            attempts,
            attempt_index,
            "denied",
            "self_dispatch",
            Some(error.clone()),
            WorkerTranscriptFlags::default(),
        );
        budget.record_outcome("denied", Some(&error));
        return Err(error);
    }
    let Some(canonical) = peers
        .iter()
        .find(|name| name.eq_ignore_ascii_case(&target))
        .cloned()
    else {
        let error = format!("Unbekannter Agent: {target}");
        finish_worker_attempt(
            attempts,
            attempt_index,
            "denied",
            "unknown_target",
            Some(error.clone()),
            WorkerTranscriptFlags::default(),
        );
        budget.record_outcome("denied", Some(&error));
        return Err(error);
    };
    attempts[attempt_index].canonical_agent = Some(canonical.clone());
    attempts[attempt_index].agent = canonical.clone();
    attempts[attempt_index].task_id = extract_task_id(&text);
    let normalized = canonical.to_ascii_lowercase();
    let is_ship = normalized.contains("github")
        || normalized.contains("dokumen")
        || normalized.contains("docs");
    if is_ship {
        let review_ok = delegations.iter().any(|d| {
            d.agent.to_ascii_lowercase().contains("review") && reply_grants_review_ok(&d.reply)
        }) || transcript_grants_review_ok(orchestrator_name);
        if !review_ok {
            let error =
                "Gate: github_pfleger/dokumentator erst nach REVIEW_OK vom Reviewer".to_string();
            finish_worker_attempt(
                attempts,
                attempt_index,
                "denied",
                "review_gate",
                Some(error.clone()),
                WorkerTranscriptFlags::default(),
            );
            budget.record_outcome("denied", Some(&error));
            return Err(error);
        }
    }
    if let Err(error) = budget.admit_worker_start() {
        finish_worker_attempt(
            attempts,
            attempt_index,
            "denied",
            "cap_rejected",
            Some(error.clone()),
            WorkerTranscriptFlags::default(),
        );
        budget.record_outcome("denied", Some(&error));
        return Err(error);
    }
    budget.record_worker_start();

    match run_worker(orchestrator_name, &canonical, &text) {
        Ok(worker) => {
            finish_worker_attempt(
                attempts,
                attempt_index,
                "success",
                "worker_completed",
                None,
                worker.transcript,
            );
            budget.record_outcome("success", None);
            delegations.push(AgentDelegation {
                agent: canonical.clone(),
                reply: worker.reply.clone(),
            });
            Ok(format!("Agent {canonical} antwortete:\n{}", worker.reply))
        }
        Err(failure) => {
            let outcome = if failure.phase == "worker_failed" {
                "failed"
            } else {
                "denied"
            };
            finish_worker_attempt(
                attempts,
                attempt_index,
                outcome,
                failure.phase,
                Some(failure.error.clone()),
                failure.transcript,
            );
            budget.record_outcome(outcome, Some(&failure.error));
            Err(failure.error)
        }
    }
}

/// Setzt den vom Runtime beobachteten Raw-Call-Zaehler als kanonisches
/// Feld. Ein modellseitiger, abweichender Wert wird entfernt, damit der
/// Abschlussbericht nicht eine technisch falsche Zahl behauptet.
fn canonicalize_worker_calls_marker(reply: &str, raw_attempts: usize) -> String {
    let mut kept: Vec<&str> = reply
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            let is_worker_marker = trimmed.strip_prefix("WORKER_CALLS_USED=").is_some();
            !is_worker_marker
        })
        .collect();
    while kept.last().is_some_and(|line| line.trim().is_empty()) {
        kept.pop();
    }
    let mut out = kept.join("\n");
    out.push_str("\n\nWORKER_CALLS_USED=");
    out.push_str(&raw_attempts.to_string());
    out
}

fn agent_message_turn(body: &str) -> Result<AgentMessageResult, AgentMessageFailure> {
    let parsed: AgentMessageBody = serde_json::from_str(body)
        .map_err(|e| AgentMessageFailure::from(format!("JSON ungültig: {e}")))?;
    let agent_name = parsed
        .agent
        .or(parsed.name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AgentMessageFailure::from("agent fehlt".to_string()))?;
    let user_text = parsed
        .text
        .or(parsed.message)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AgentMessageFailure::from("text fehlt".to_string()))?;

    let spec = load_agent(&agent_name)?;
    let task = spec
        .get("task")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let role = agent_role(&spec);
    let wanted_brain = spec.get("brain").and_then(|v| v.as_str()).unwrap_or("auto");
    let brain = resolve_agent_brain(wanted_brain)?;
    let headless = !webview_visible(&brain);
    let peers: Vec<String> = agent_names()
        .into_iter()
        .filter(|n| !n.eq_ignore_ascii_case(&agent_name))
        .collect();
    let prompt = if role == "orchestrator" {
        build_orchestrator_prompt(&agent_name, &task, &user_text, &peers)
    } else {
        build_agent_prompt(&agent_name, &task, &user_text)
    };

    let _ = append_transcript(&agent_name, "user", &user_text);
    webagent_core::session_log::append_meta(
        "launcher_agent_message",
        json!({
            "agent": agent_name,
            "brain": brain,
            "role": role,
            "headless": headless,
            "chars": user_text.chars().count(),
        }),
    );

    let local_only = webagent_core::config::local_only_mode();
    let max_worker_calls = webagent_core::config::max_worker_calls_per_turn();
    let tools = if role == "orchestrator" {
        orchestrator_tool_set(local_only, &agent_name)
    } else {
        webagent_api::agent_tools::managed_browser_tools()
    };
    let mut delegations: Vec<AgentDelegation> = Vec::new();
    let mut worker_attempts: Vec<WorkerCallAttempt> = Vec::new();
    let mut worker_budget = WorkerCallBudget::new(max_worker_calls, local_only);
    let turn_id = next_turn_id();
    let orch_name = agent_name.clone();
    let peers_for_handler = peers.clone();
    let resume = prepare_agent_resume(&agent_name, &brain);

    let turn_result = if role == "orchestrator" {
        let exe_path = std::env::current_exe().map_err(|e| format!("EXE-Pfad: {e}"))?;
        let mut evolve_baseline_mtime = latest_self_research_mtime().unwrap_or(0);
        let mut handler =
            |call: &webagent_core::inference_types::BrowserToolCall| -> Result<String, String> {
                match call.name.as_str() {
                    "start_autoresearch_self" if local_only => Err(
                        "local_only_denied: Autoresearch ist im Local-only-Modus gesperrt".into(),
                    ),
                    "autoresearch_history" if local_only => Err(
                        "local_only_denied: Autoresearch-Historie ist im Local-only-Modus gesperrt"
                            .into(),
                    ),
                    "start_autoresearch_self" => {
                        evolve_baseline_mtime =
                            latest_self_research_mtime().unwrap_or(evolve_baseline_mtime);
                        spawn_evolve(&exe_path)
                    }
                    "autoresearch_history" => {
                        let wait =
                            webagent_api::agent_tools::autoresearch_history_wait_seconds(call);
                        autoresearch_history_observation(evolve_baseline_mtime, wait)
                    }
                    "message_agent"
                        if local_only && !agent_name.eq_ignore_ascii_case("teamleiter") =>
                    {
                        Err(deny_message_agent_for_identity(
                            call,
                            &turn_id,
                            &mut worker_attempts,
                            &mut worker_budget,
                            &agent_name,
                        ))
                    }
                    "message_agent" => {
                        let attempt_index = worker_attempts.len();
                        handle_message_agent_call(
                            call,
                            &turn_id,
                            MessageAgentContext {
                                attempt_index,
                                peers: &peers_for_handler,
                                budget: &mut worker_budget,
                                attempts: &mut worker_attempts,
                                delegations: &mut delegations,
                                orchestrator_name: &orch_name,
                            },
                            run_worker_turn,
                        )
                    }
                    other => Err(format!("Orchestrator-Tool '{other}' unbekannt")),
                }
            };
        if local_only {
            webagent_api::agent_tools::run_managed_tool_turn_with_session_terminal_on_custom_error(
                &brain,
                &prompt,
                headless,
                &tools,
                webagent_api::agent_tools::ORCHESTRATOR_MAX_ROUNDS,
                resume.as_deref(),
                Some(&mut handler),
            )
        } else {
            webagent_api::agent_tools::run_managed_tool_turn_with_session(
                &brain,
                &prompt,
                headless,
                &tools,
                webagent_api::agent_tools::ORCHESTRATOR_MAX_ROUNDS,
                resume.as_deref(),
                Some(&mut handler),
            )
        }
    } else {
        webagent_api::agent_tools::run_managed_tool_turn_plain_with_session(
            &brain,
            &prompt,
            headless,
            &tools,
            webagent_api::agent_tools::DEFAULT_MAX_ROUNDS,
            resume.as_deref(),
        )
    };
    let turn = match turn_result {
        Ok(turn) => turn,
        Err(error) => {
            return Err(AgentMessageFailure {
                error,
                worker_call_attempts: worker_attempts,
            });
        }
    };
    if let Some(url) = turn.session_url.as_deref() {
        save_agent_session_url(&agent_name, &brain, url);
    }

    let mut reply = turn.reply.trim().to_string();

    // Im Local-only-Lauf ist ausschliesslich der explizite, getracehte
    // `message_agent`-Call erlaubt. Die alte @Name-Abkuerzung bleibt daher im
    // normalen Modus, wird aber nicht als roher Worker-Call verbucht.
    if role == "orchestrator" && !local_only {
        if let Some(mentioned) = crate::group_run::parse_at_mention(&reply, &peers) {
            match reserve_at_mention_worker(&mentioned, &mut worker_budget, &delegations) {
                Ok(()) => match run_worker_turn(&agent_name, &mentioned, &reply) {
                    Ok(worker) => {
                        delegations.push(AgentDelegation {
                            agent: mentioned.clone(),
                            reply: worker.reply.clone(),
                        });
                        let _ = append_transcript(
                            &agent_name,
                            "sys",
                            &format!("→ delegiert an {mentioned}"),
                        );
                        reply = format!("{reply}\n\n[{mentioned}]\n{}", worker.reply);
                    }
                    Err(failure) => {
                        let _ = append_transcript(
                            &agent_name,
                            "sys",
                            &format!("Delegation @{mentioned} fehlgeschlagen: {}", failure.error),
                        );
                    }
                },
                Err(error) => {
                    let _ = append_transcript(
                        &agent_name,
                        "sys",
                        &format!("Delegation @{mentioned} nicht gestartet: {error}"),
                    );
                }
            }
        }
    }

    if role == "orchestrator" && local_only {
        reply = canonicalize_worker_calls_marker(&reply, worker_attempts.len());
    }

    let _ = append_transcript(&agent_name, "agent", &reply);
    Ok(AgentMessageResult {
        agent: agent_name,
        brain,
        reply,
        tools_used: turn.tools_used,
        delegations,
        worker_call_attempts: worker_attempts,
    })
}

fn json_slot_email(body: &str) -> Result<SlotEmailRequest, String> {
    let parsed: SlotEmailBody =
        serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let brain = parsed
        .brain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "brain fehlt".to_string())?;
    if !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    let slot = parsed
        .slot
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "slot fehlt".to_string())?;
    Ok(SlotEmailRequest {
        brain,
        slot,
        email: parsed.email,
    })
}

fn json_brain(body: &str) -> Result<String, String> {
    let parsed: BrainBody =
        serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let brain = parsed
        .brain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "brain fehlt".to_string())?;
    if !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    Ok(brain)
}

fn json_login(body: &str) -> Result<LoginRequest, String> {
    let parsed: LoginBody =
        serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let brain = parsed
        .brain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "brain fehlt".to_string())?;
    if !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    let slot = parsed
        .slot
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(LoginRequest {
        brain,
        mode: parsed.mode,
        slot,
    })
}

fn json_pool(body: &str) -> Result<PoolRequest, String> {
    let parsed: PoolBody = serde_json::from_str(body).map_err(|e| format!("JSON ungültig: {e}"))?;
    let brain = parsed
        .brain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "brain fehlt".to_string())?;
    if !available_brain_ids().iter().any(|id| id == &brain) {
        return Err(format!("Unbekanntes Brain: {brain}"));
    }
    let slots = parsed
        .slots
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    Ok(PoolRequest { brain, slots })
}

/// Nutzer-Anzeige: interne Slot-IDs `acct-N` → `account-N` (Profile bleiben `acct-`).
fn display_slot_id(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("acct-") {
        format!("account-{rest}")
    } else {
        id.to_string()
    }
}

/// Max. gleichzeitig laufende Brain-Status-Probes (Kaskade).
const STATUS_BRAIN_PARALLEL: usize = 4;

enum StatusProbeEv {
    Step {
        brain: String,
        slot: String,
    },
    Brain {
        row: Result<serde_json::Value, String>,
    },
}

/// NDJSON-Stream: plan → step* → brain* → done (Concrete Prüfschnitte für die UI).
/// `only_brain`: nur dieses Brain prüfen (pro-Brain-Refresh). Kein Auto-Align.
/// Brains laufen kaskadiert bis zu [`STATUS_BRAIN_PARALLEL`] parallel; Slots
/// innerhalb eines Brains bleiben sequentiell.
fn write_status_stream(stream: &mut TcpStream, only_brain: Option<&str>) -> Result<(), String> {
    let header = "HTTP/1.1 200 OK\r\n\
Content-Type: application/x-ndjson; charset=utf-8\r\n\
Cache-Control: no-cache\r\n\
Connection: close\r\n\
Access-Control-Allow-Origin: *\r\n\r\n";
    stream
        .write_all(header.as_bytes())
        .map_err(|e| format!("Status-Header: {e}"))?;
    stream.flush().map_err(|e| format!("Status-Flush: {e}"))?;

    let brain_ids: Vec<String> = match only_brain {
        Some(b) => {
            if !available_brain_ids().iter().any(|id| id == b) {
                return Err(format!("Unbekanntes Brain: {b}"));
            }
            vec![b.to_string()]
        }
        None => available_brain_ids(),
    };
    let mut plan: Vec<(String, String)> = Vec::new();
    for id in &brain_ids {
        let reg = webagent_core::account_slots::load_or_migrate(id);
        for slot in &reg.slots {
            plan.push((id.clone(), slot.id.clone()));
        }
    }
    let total = plan.len().max(1);
    let parallel = STATUS_BRAIN_PARALLEL.min(brain_ids.len().max(1));
    write_ndjson_line(
        stream,
        &json!({
            "event": "plan",
            "total": total,
            "brain_count": brain_ids.len(),
            "parallel": parallel,
            "label": format!(
                "Prüfplan: {total} Slot(s) · {} Brain(s) · bis {parallel} parallel",
                brain_ids.len()
            ),
        }),
    )?;

    let mut brains: Vec<serde_json::Value> = Vec::new();
    let mut step_index = 0usize;
    let mut queue: VecDeque<String> = brain_ids.into();
    let (tx, rx) = mpsc::channel::<StatusProbeEv>();
    let mut inflight = 0usize;

    while inflight < STATUS_BRAIN_PARALLEL {
        let Some(id) = queue.pop_front() else {
            break;
        };
        let txw = tx.clone();
        inflight += 1;
        thread::spawn(move || {
            let brain_for_step = id.clone();
            let tx_step = txw.clone();
            let row = probe_brain_status_with_progress(&id, &mut |slot_id| {
                let _ = tx_step.send(StatusProbeEv::Step {
                    brain: brain_for_step.clone(),
                    slot: slot_id.to_string(),
                });
                Ok(())
            });
            let _ = txw.send(StatusProbeEv::Brain { row });
        });
    }

    while inflight > 0 {
        match rx.recv() {
            Ok(StatusProbeEv::Step { brain, slot }) => {
                step_index += 1;
                let label = format!("{brain} · {}", display_slot_id(&slot));
                write_ndjson_line(
                    stream,
                    &json!({
                        "event": "step",
                        "index": step_index,
                        "total": total,
                        "brain": brain,
                        "slot": slot,
                        "label": label,
                    }),
                )?;
            }
            Ok(StatusProbeEv::Brain { row }) => {
                inflight -= 1;
                match row {
                    Ok(row) => {
                        write_ndjson_line(
                            stream,
                            &json!({
                                "event": "brain",
                                "brain": row.clone(),
                            }),
                        )?;
                        brains.push(row);
                    }
                    Err(e) => {
                        write_ndjson_line(
                            stream,
                            &json!({
                                "event": "error",
                                "error": e,
                            }),
                        )?;
                    }
                }
                // Nächstes Brain nachziehen (Kaskade).
                if let Some(id) = queue.pop_front() {
                    let txw = tx.clone();
                    inflight += 1;
                    thread::spawn(move || {
                        let brain_for_step = id.clone();
                        let tx_step = txw.clone();
                        let row = probe_brain_status_with_progress(&id, &mut |slot_id| {
                            let _ = tx_step.send(StatusProbeEv::Step {
                                brain: brain_for_step.clone(),
                                slot: slot_id.to_string(),
                            });
                            Ok(())
                        });
                        let _ = txw.send(StatusProbeEv::Brain { row });
                    });
                }
            }
            Err(_) => break,
        }
    }
    drop(tx);

    brains.sort_by(|a, b| {
        a.get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .cmp(b.get("id").and_then(|v| v.as_str()).unwrap_or(""))
    });

    write_ndjson_line(
        stream,
        &json!({
            "event": "done",
            "brains": brains,
            "email_order": webagent_core::account_slots::load_email_order(),
            "note": "Status gegen Account-Slots (profiles/<brain>, profiles/<brain>__acct-N). Bis 4 Brains parallel. Kein Auto-Align — dafür „Accounts ausrichten“.",
        }),
    )?;
    Ok(())
}

/// Registry-Snapshot ohne Browser-Probe (Start mit übersprungener Prüfung).
fn write_accounts_snapshot(stream: &mut TcpStream, only_brain: Option<&str>) -> Result<(), String> {
    let brain_ids: Vec<String> = match only_brain {
        Some(b) => {
            if !available_brain_ids().iter().any(|id| id == b) {
                return Err(format!("Unbekanntes Brain: {b}"));
            }
            vec![b.to_string()]
        }
        None => available_brain_ids(),
    };
    let mut brains: Vec<serde_json::Value> = brain_ids
        .iter()
        .map(|id| brain_row_from_registry(id))
        .collect();
    brains.sort_by(|a, b| {
        a.get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .cmp(b.get("id").and_then(|v| v.as_str()).unwrap_or(""))
    });
    write_json(
        stream,
        200,
        json!({
            "brains": brains,
            "email_order": webagent_core::account_slots::load_email_order(),
            "note": "Registry-Stand ohne Live-Prüfung.",
            "cached": true,
        }),
    )
}

fn slot_id_ord(row: &serde_json::Value) -> u64 {
    row.get("id")
        .and_then(|v| v.as_str())
        .and_then(|s| s.strip_prefix("acct-"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(999)
}

fn brain_row_from_registry(id: &str) -> serde_json::Value {
    use webagent_core::account_slots::{self, PRIMARY_SLOT_ID};
    // DOM-blinde Brains: acct-N aus email_order beschriften; Junk-Mails streichen.
    let _ = account_slots::fill_missing_emails_from_order(id);
    let reg = account_slots::load_or_migrate(id);
    let mut logged_in_count = 0usize;
    let mut any_logged_in = false;
    let mut any_logged_out = false;
    let mut slot_rows: Vec<serde_json::Value> = Vec::new();
    for slot in &reg.slots {
        let status = match slot.logged_in {
            Some(true) => {
                any_logged_in = true;
                logged_in_count += 1;
                "logged_in"
            }
            Some(false) => {
                any_logged_out = true;
                "logged_out"
            }
            None => "unknown",
        };
        let email = slot
            .email
            .as_deref()
            .and_then(account_slots::plausible_account_email);
        let display_n = email
            .as_deref()
            .and_then(account_slots::email_order_index)
            .or_else(|| {
                slot.id
                    .strip_prefix("acct-")
                    .and_then(|n| n.parse::<u32>().ok())
            });
        slot_rows.push(json!({
            "id": slot.id,
            "label": slot.label,
            "status": status,
            "email": email,
            "display_n": display_n,
            "in_pool": account_slots::slot_in_pool(slot),
            "dir": slot.dir,
        }));
    }
    // Stabile Reihenfolge nach acct-N (nicht Mail-Index — sonst 1/2/3/6/7/7).
    slot_rows.sort_by_key(slot_id_ord);
    let pool_count = reg
        .slots
        .iter()
        .filter(|s| account_slots::slot_in_pool(s))
        .count();
    let overall = if any_logged_in {
        "logged_in"
    } else if any_logged_out {
        "logged_out"
    } else {
        "unknown"
    };
    json!({
        "id": id,
        "status": overall,
        "active_slot": reg.active,
        "logged_in_count": logged_in_count,
        "pool_count": pool_count,
        "slot_count": slot_rows.len(),
        "slots": slot_rows,
        "primary_slot": PRIMARY_SLOT_ID,
        "email_order": account_slots::load_email_order(),
    })
}

fn write_ndjson_line(stream: &mut TcpStream, value: &serde_json::Value) -> Result<(), String> {
    let mut line = value.to_string();
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| format!("NDJSON schreiben: {e}"))
}

fn probe_brain_status_with_progress<F>(
    id: &str,
    on_slot: &mut F,
) -> Result<serde_json::Value, String>
where
    F: FnMut(&str) -> Result<(), String>,
{
    use webagent_core::account_slots::{self, PRIMARY_SLOT_ID};

    let mut reg = account_slots::load_or_migrate(id);
    let mut slot_rows: Vec<serde_json::Value> = Vec::new();
    let mut any_logged_in = false;
    let mut logged_in_count = 0usize;

    for slot in reg.slots.clone() {
        on_slot(&slot.id)?;
        let path = std::path::PathBuf::from(&slot.dir);
        let mut email = slot.email.clone();
        let status = match WebBrainBackend::from_config(id) {
            Ok(backend) => {
                let backend = backend.with_profile_override(path);
                // Auge neben ↻: Status-Probe mit sichtbarem WebView (sonst headless).
                let headless = !webview_visible(id);
                let mut detail = backend.is_logged_in_quick_detail_headless(headless);
                // Flaky LoginRequired (qwen/deepseek text=-Selektoren): einmal
                // nachsetzen, bevor ein zuvor grüner Slot auf logged_out fällt.
                if matches!(&detail, Ok(d) if !d.logged_in) && slot.logged_in == Some(true) {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    if let Ok(retry) = backend.is_logged_in_quick_detail_headless(headless) {
                        detail = Ok(retry);
                    }
                }
                match detail {
                    Ok(detail) if detail.logged_in => {
                        any_logged_in = true;
                        logged_in_count += 1;
                        let probed = detail
                            .email
                            .as_deref()
                            .and_then(account_slots::plausible_account_email);
                        let stored_ok = slot
                            .email
                            .as_deref()
                            .and_then(account_slots::plausible_account_email);
                        // Neue plausible Mail übernehmen; Schrott (support@…,
                        // „Kontomenü öffnen“) löschen; gute Alt-Mail behalten.
                        // email_order wird hier bewusst NICHT erweitert (Orphans
                        // wie gduser@… dürfen keine account-7-Löcher erzeugen).
                        let (next_email, meta_email) = match (&probed, &stored_ok) {
                            (Some(p), _) => (Some(p.clone()), Some(p.as_str())),
                            (None, Some(s)) => (Some(s.clone()), None),
                            (None, None) => (None, Some("")),
                        };
                        email = next_email;
                        let _ = account_slots::set_logged_in_meta(id, &slot.id, true, meta_email);
                        "logged_in"
                    }
                    Ok(_)
                        if slot.logged_in == Some(true)
                            && matches!(id, "qwen" | "deepseek" | "kimi") =>
                    {
                        // Sticky nur bei Brains mit flaky LoginRequired-Selektoren.
                        any_logged_in = true;
                        logged_in_count += 1;
                        email = slot
                            .email
                            .as_deref()
                            .and_then(account_slots::plausible_account_email);
                        "logged_in"
                    }
                    Ok(_) => {
                        email = None;
                        let _ = account_slots::set_logged_in(id, &slot.id, false);
                        "logged_out"
                    }
                    Err(_) => "unknown",
                }
            }
            Err(_) => "unknown",
        };
        let display_n = email
            .as_deref()
            .and_then(account_slots::email_order_index)
            .or_else(|| {
                slot.id
                    .strip_prefix("acct-")
                    .and_then(|n| n.parse::<u32>().ok())
            });
        slot_rows.push(json!({
            "id": slot.id,
            "label": slot.label,
            "status": status,
            "email": email,
            "display_n": display_n,
            "in_pool": account_slots::slot_in_pool(&slot),
            "dir": slot.dir,
        }));
    }

    // DOM ohne Mail (deepseek/kimi/…): acct-N aus email_order nachtragen.
    let _ = account_slots::fill_missing_emails_from_order(id);
    // Registry nach Probes neu laden (logged_in + ggf. Order-Mails).
    reg = account_slots::load_or_migrate(id);
    for row in &mut slot_rows {
        let Some(sid) = row.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(slot) = reg.slot(sid) else {
            continue;
        };
        let email = slot
            .email
            .as_deref()
            .and_then(account_slots::plausible_account_email);
        let display_n = email
            .as_deref()
            .and_then(account_slots::email_order_index)
            .or_else(|| {
                sid.strip_prefix("acct-")
                    .and_then(|n| n.parse::<u32>().ok())
            });
        if let Some(e) = email {
            row["email"] = json!(e);
        }
        if let Some(n) = display_n {
            row["display_n"] = json!(n);
        }
    }
    let active = reg.active.clone();
    let pool_count = reg
        .slots
        .iter()
        .filter(|s| account_slots::slot_in_pool(s))
        .count();
    let overall = if any_logged_in {
        "logged_in"
    } else if slot_rows
        .iter()
        .any(|s| s.get("status") == Some(&json!("logged_out")))
    {
        "logged_out"
    } else {
        "unknown"
    };

    slot_rows.sort_by_key(slot_id_ord);

    let row = json!({
        "id": id,
        "status": overall,
        "active_slot": active,
        "logged_in_count": logged_in_count,
        "pool_count": pool_count,
        "slot_count": slot_rows.len(),
        "slots": slot_rows,
        "primary_slot": PRIMARY_SLOT_ID,
        "email_order": account_slots::load_email_order(),
    });
    webagent_core::session_log::append_meta("launcher_status", row.clone());
    Ok(row)
}

/// Startet Login. Rueckgabe: optionale Erfolgsmeldung (Slot-Hinweis).
fn spawn_login(
    exe: &std::path::Path,
    brain: Option<&str>,
    mode: Option<&str>,
    slot: Option<&str>,
) -> Result<Option<String>, String> {
    use webagent_core::account_slots;

    let mut cmd = Command::new(exe);
    let mut message = None;
    match brain {
        Some(b) => {
            let reg = account_slots::load_or_migrate(b);
            let any_in = reg.slots.iter().any(|s| s.logged_in == Some(true));
            let mode = mode.unwrap_or(if any_in { "add" } else { "relogin" });
            let (slot_id, profile_dir) = if mode.eq_ignore_ascii_case("slot") {
                let slot_id = slot
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("{b}: slot fehlt für gezieltes Login"))?;
                let Some(found) = reg.slot(slot_id) else {
                    return Err(format!("unbekannter Slot {slot_id} fuer {b}"));
                };
                let _ = account_slots::set_active(b, slot_id);
                (found.id.clone(), found.dir.clone())
            } else if mode.eq_ignore_ascii_case("add") {
                let (_reg, slot) = account_slots::allocate_or_recycle_slot(b)?;
                (slot.id, slot.dir)
            } else {
                let (_reg, dir, id) = account_slots::resolve_active_profile(b);
                (id, dir.to_string_lossy().into_owned())
            };
            cmd.args([
                "login",
                "--brain",
                b,
                "--force",
                "--timeout",
                "600",
                "--account",
                &slot_id,
                "--profile-dir",
                &profile_dir,
            ]);
            let slot_label = display_slot_id(&slot_id);
            message = Some(if mode.eq_ignore_ascii_case("add") {
                format!("+ {slot_label} für {b} — Login-Fenster gestartet.")
            } else {
                format!("Login für {b} ({slot_label}) gestartet (sichtbares Fenster).")
            });
        }
        None => {
            cmd.arg("login-all");
        }
    }
    // Fenster nicht wegparken; neue Konsole fuer Logzeilen.
    cmd.env("WEBAGENT_KEEP_WINDOWS_VISIBLE", "1");
    // Shared-Master wuerde Slot-Profile ueberschreiben.
    cmd.env("WEBAGENT_USE_SHARED_BROWSER", "0");
    webagent_core::session_log::append_meta(
        "launcher_spawn",
        json!({
            "action": "login",
            "brain": brain,
            "mode": mode,
            "slot": slot,
            "message": message
        }),
    );
    spawn_detached(cmd)?;
    Ok(message)
}

/// Neuen Launcher aus der (ggf. gerade aktualisierten) EXE starten.
fn spawn_launcher_restart(exe: &std::path::Path) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.arg("launcher");
    webagent_core::session_log::append_meta("launcher_spawn", json!({ "action": "restart" }));
    spawn_detached(cmd)?;
    Ok(())
}

fn spawn_chat(exe: &std::path::Path, brain: &str) -> Result<(), String> {
    // Sichtbarer WebView: kein --headless. Neues Terminal fuer den Chat-TUI.
    // Bridge mit SHARED_BROWSER haelt oft den WebView-Thread — Chat bekommt
    // dann Navigation-Timeouts ("Page-Befehl timeout"). Deshalb api-serve
    // stoppen und Shared-Browser fuer den Chat ausdruecklich aus.
    let reg = webagent_core::account_slots::ensure_active_in_pool(brain)?;
    stop_api_serve_bridge();
    let mut cmd = Command::new(exe);
    cmd.args(["chat", "--brain", brain]);
    cmd.env("WEBAGENT_KEEP_WINDOWS_VISIBLE", "1");
    cmd.env("WEBAGENT_USE_SHARED_BROWSER", "0");
    // Default recv=8s ist zu knapp, wenn Claude.ai/CF langsam startet.
    cmd.env("WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS", "45000");
    cmd.env("WEBAGENT_BROWSER_NAV_TIMEOUT_MS", "60000");
    webagent_core::session_log::append_meta(
        "launcher_spawn",
        json!({
            "action": "chat",
            "brain": brain,
            "active": reg.active,
            "pool": reg
                .slots
                .iter()
                .filter(|s| webagent_core::account_slots::slot_in_pool(s))
                .map(|s| s.id.clone())
                .collect::<Vec<_>>(),
        }),
    );
    spawn_detached(cmd)?;
    Ok(())
}

/// Launcher-Default für „start evolving“: leichter als CLI-Defaults (10/10/3),
/// ohne `--implement` (nur Ranking/Konsens). Spawn über denselben Detach-Pfad
/// wie Login/Chat (kein ERROR_NOT_SUPPORTED / os error 50).
const EVOLVE_ARGS: &[&str] = &[
    "autoresearch-self",
    "--suggestions",
    "3",
    "--top",
    "5",
    "--consensus-rounds",
    "2",
];

fn spawn_evolve(exe: &std::path::Path) -> Result<String, String> {
    // Vorher active auf ersten eingeloggten Pool-Slot je Brain setzen —
    // Swarm-Clone/autoresearch liest sonst oft blind profiles/<brain> (= acct-1).
    let mut preferred = serde_json::Map::new();
    for brain in available_brain_ids() {
        match webagent_core::account_slots::ensure_active_in_pool(&brain) {
            Ok(reg) => {
                preferred.insert(brain, json!(reg.active));
            }
            Err(e) => {
                preferred.insert(brain, json!({ "error": e }));
            }
        }
    }
    let mut cmd = Command::new(exe);
    cmd.args(EVOLVE_ARGS);
    cmd.env("WEBAGENT_KEEP_WINDOWS_VISIBLE", "1");
    cmd.env("WEBAGENT_USE_SHARED_BROWSER", "0");
    webagent_core::session_log::append_meta(
        "launcher_spawn",
        json!({
            "action": "evolve",
            "args": EVOLVE_ARGS,
            "preferred_active": preferred,
        }),
    );
    spawn_detached(cmd)?;
    Ok(
        "start evolving gestartet: autoresearch-self --suggestions 3 --top 5 --consensus-rounds 2 (ohne --implement; Profile unangetastet)."
            .into(),
    )
}

/// Liest `data/memory/wiki/self-research-*.md` (LokalAppData), neueste zuerst.
fn evolve_history_json() -> Result<serde_json::Value, String> {
    use std::time::SystemTime;
    use webagent_core::config::data_dir;
    use webagent_core::wiki_memory::WikiMemory;

    let root = data_dir().join("memory").join("wiki");
    let wiki = WikiMemory::new(&root);
    let mut runs: Vec<serde_json::Value> = Vec::new();

    for slug in wiki.list_pages()? {
        if !slug.starts_with("self-research-") {
            continue;
        }
        let page = match wiki.read_page(&slug) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let path = root.join(format!("{slug}.md"));
        let mtime = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let stamp = slug
            .strip_prefix("self-research-")
            .unwrap_or(&slug)
            .replace('_', "-");
        let (outcome, top1) = summarize_self_research_body(&page.body);
        runs.push(json!({
            "slug": slug,
            "stamp": stamp,
            "mtime": mtime,
            "title": page.title,
            "outcome": outcome,
            "top1": top1,
        }));
    }

    runs.sort_by(|a, b| {
        let ma = a.get("mtime").and_then(|v| v.as_u64()).unwrap_or(0);
        let mb = b.get("mtime").and_then(|v| v.as_u64()).unwrap_or(0);
        mb.cmp(&ma)
    });
    let total = runs.len();
    runs.truncate(20);

    let mut lines = Vec::new();
    if runs.is_empty() {
        lines.push("(noch keine self-research-* Wiki-Seiten unter data/memory/wiki)".into());
    } else {
        for r in &runs {
            let stamp = r.get("stamp").and_then(|v| v.as_str()).unwrap_or("?");
            let outcome = r.get("outcome").and_then(|v| v.as_str()).unwrap_or("");
            let top1 = r.get("top1").and_then(|v| v.as_str()).unwrap_or("");
            let mut line = format!("• {stamp} — {outcome}");
            if !top1.is_empty() {
                line.push_str("\n  Top-1: ");
                line.push_str(top1);
            }
            lines.push(line);
        }
    }

    Ok(json!({
        "source": root.display().to_string(),
        "count": total,
        "shown": runs.len(),
        "runs": runs,
        "summary": lines.join("\n\n"),
    }))
}

/// Neuestes Wiki-mtime der self-research Historie (0 wenn leer).
fn latest_self_research_mtime() -> Result<u64, String> {
    let j = evolve_history_json()?;
    Ok(j.get("runs")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|o| o.get("mtime"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0))
}

/// Teamleiter-Tool: optional warten, dann Zusammenfassung für Delegation an Coder.
fn autoresearch_history_observation(
    baseline_mtime: u64,
    wait_seconds: u64,
) -> Result<String, String> {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(wait_seconds);
    loop {
        let j = evolve_history_json()?;
        let summary = j
            .get("summary")
            .and_then(|s| s.as_str())
            .unwrap_or("(leer)")
            .to_string();
        let newest = latest_self_research_mtime()?;
        let has_new = newest > baseline_mtime && !summary.contains("noch keine");
        if has_new || wait_seconds == 0 || Instant::now() >= deadline {
            let top1 = j
                .get("runs")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|o| o.get("top1"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let status = if has_new {
                "abgeschlossen (neuer Lauf)"
            } else if wait_seconds > 0 {
                "Timeout — Lauf evtl. noch aktiv; erneut autoresearch_history oder Nutzer informieren"
            } else {
                "Momentaufnahme"
            };
            return Ok(format!(
                "autoresearch_history ({status}):\n{summary}\n\
                 Top-1 fuer Delegation: {top1}"
            ));
        }
        thread::sleep(Duration::from_secs(20));
    }
}

/// Kurzfassung aus Wiki-Body: Konsens-Zeile + erster Ranglisten-Eintrag.
fn summarize_self_research_body(body: &str) -> (String, String) {
    let mut outcome = String::new();
    let mut top1 = String::new();
    let mut in_rank = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("Abstimmung:") || t.starts_with("Swarm-Selbstbewertung:") {
            if outcome.is_empty() {
                outcome = t.to_string();
            } else if t.starts_with("Abstimmung:") {
                outcome = format!("{outcome}; {t}");
            }
        }
        if t == "## Rangliste" {
            in_rank = true;
            continue;
        }
        if in_rank {
            if t.starts_with('#') {
                break;
            }
            if let Some(rest) = t.strip_prefix("1.") {
                top1 = rest.trim().to_string();
                // Punkte-Prefix kürzen: "[30 Punkte, 6 Stimmen] text" → text
                if let Some(idx) = top1.find(']') {
                    top1 = top1[idx + 1..].trim().to_string();
                }
                break;
            }
        }
    }
    if outcome.is_empty() {
        outcome = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("(kein Text)")
            .chars()
            .take(120)
            .collect();
    }
    if top1.chars().count() > 140 {
        top1 = format!("{}…", top1.chars().take(139).collect::<String>());
    }
    (outcome, top1)
}

/// Beendet lokale `api serve`-Prozesse derselben EXE (Port 8788), damit der
/// Chat den WebView nicht mit der Shared-Bridge teilen muss.
fn stop_api_serve_bridge() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='webagent.exe'\" | Where-Object { $_.CommandLine -like '*api serve*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("pkill")
            .args(["-f", "webagent.*api serve"])
            .status();
    }
}

fn spawn_detached(cmd: Command) -> Result<(), String> {
    #[cfg(windows)]
    {
        // Nach FreeConsole + WebView2-Statusprobes steckt der Doppelklick-
        // Launcher in einem Job. CREATE_NEW_CONSOLE *und* CREATE_NO_WINDOW
        // (PR #200 `cmd /c start`) liefern dann beide ERROR_NOT_SUPPORTED (50).
        // Reihenfolge: plain CreateProcess → ShellExecuteW → explorer.
        spawn_windows_detached(&cmd)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = cmd;
        cmd.spawn()
            .map_err(|e| format!("Prozessstart fehlgeschlagen: {e}"))?;
        Ok(())
    }
}

/// Windows-Detach ohne Konsolen-Creation-Flags (Job-/WebView2-fest).
#[cfg(windows)]
fn spawn_windows_detached(cmd: &Command) -> Result<(), String> {
    let mut errors = Vec::new();

    // 1) Plain CreateProcess — erbt Env, keine CREATE_*_CONSOLE/NO_WINDOW.
    match spawn_create_process(cmd, 0) {
        Ok(()) => {
            log_spawn_method("create_process_plain");
            return Ok(());
        }
        Err(e) => errors.push(format!("CreateProcess(0): {e}")),
    }

    // 2) DETACHED_PROCESS (kein Konsolen-Flag, kein neues Fenster-Flag).
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    match spawn_create_process(cmd, DETACHED_PROCESS) {
        Ok(()) => {
            log_spawn_method("create_process_detached");
            return Ok(());
        }
        Err(e) => errors.push(format!("CreateProcess(DETACHED): {e}")),
    }

    // 3) ShellExecuteW — gleicher Pfad wie Browser-Open im Launcher.
    match spawn_via_shell_execute(cmd) {
        Ok(()) => {
            log_spawn_method("shell_execute");
            return Ok(());
        }
        Err(e) => errors.push(format!("ShellExecute: {e}")),
    }

    // 4) explorer.exe als Out-of-Job-Proxy (Parent des Launchers ist explorer).
    match spawn_via_explorer(cmd) {
        Ok(()) => {
            log_spawn_method("explorer");
            return Ok(());
        }
        Err(e) => errors.push(format!("explorer: {e}")),
    }

    // 5) Login in-process (kein CreateProcess) — greift, wenn der Job jeden
    //    Child-Start mit ERROR_NOT_SUPPORTED ablehnt.
    if command_is_login(cmd) {
        match spawn_login_in_process(cmd) {
            Ok(()) => {
                log_spawn_method("in_process_login");
                return Ok(());
            }
            Err(e) => errors.push(format!("in_process: {e}")),
        }
    }

    Err(format!(
        "Prozessstart fehlgeschlagen: {}",
        errors.join(" | ")
    ))
}

#[cfg(windows)]
fn log_spawn_method(method: &str) {
    webagent_core::session_log::append_meta("launcher_spawn_method", json!({ "method": method }));
}

#[cfg(windows)]
fn spawn_create_process(cmd: &Command, flags: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let mut child = Command::new(cmd.get_program());
    child.args(cmd.get_args());
    apply_cmd_env_and_dir(cmd, &mut child);
    if flags != 0 {
        child.creation_flags(flags);
    }
    child.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn apply_cmd_env_and_dir(from: &Command, to: &mut Command) {
    for (key, value) in from.get_envs() {
        match value {
            Some(v) => {
                to.env(key, v);
            }
            None => {
                to.env_remove(key);
            }
        }
    }
    if let Some(dir) = from.get_current_dir() {
        to.current_dir(dir);
    }
}

/// ShellExecuteW mit Temp-.cmd, damit Env-Vars (KEEP_WINDOWS / SHARED_BROWSER) ankommen.
#[cfg(windows)]
fn spawn_via_shell_execute(cmd: &Command) -> Result<(), String> {
    let script = write_spawn_cmd_script(cmd)?;
    let path = script.to_string_lossy();
    if windows_shell_execute(&path, None) {
        Ok(())
    } else {
        let _ = std::fs::remove_file(&script);
        Err("ShellExecuteW Rueckgabe <= 32".into())
    }
}

/// `explorer.exe /root,...` startet nicht zuverlässig mit Args — stattdessen
/// ShellExecute der .cmd über den bekannten Explorer-Parent-Pfad: `explorer.exe`
/// als File mit der .cmd als Parameter öffnet die Datei out-of-job.
#[cfg(windows)]
fn spawn_via_explorer(cmd: &Command) -> Result<(), String> {
    let script = write_spawn_cmd_script(cmd)?;
    let params = format!("\"{}\"", script.to_string_lossy());
    if windows_shell_execute("explorer.exe", Some(&params)) {
        Ok(())
    } else {
        let _ = std::fs::remove_file(&script);
        Err("explorer ShellExecute fehlgeschlagen".into())
    }
}

#[cfg(windows)]
fn write_spawn_cmd_script(cmd: &Command) -> Result<std::path::PathBuf, String> {
    let program = cmd.get_program().to_string_lossy();
    let mut lines = String::from("@echo off\r\n");
    for (key, value) in cmd.get_envs() {
        if let Some(v) = value {
            let k = key.to_string_lossy();
            let v = v.to_string_lossy();
            // Keine Anfuehrung fuer set — Werte hier sind einfache Flags/Zahlen.
            lines.push_str(&format!("set {k}={v}\r\n"));
        }
    }
    lines.push_str("start \"\" ");
    lines.push_str(&quote_cmd_arg(&program));
    for arg in cmd.get_args() {
        lines.push(' ');
        lines.push_str(&quote_cmd_arg(&arg.to_string_lossy()));
    }
    lines.push_str("\r\n");

    // Eindeutiger Name pro Versuch, sonst kollidieren parallele Klicks.
    let path = std::env::temp_dir().join(format!(
        "webagent-launcher-spawn-{}-{}.cmd",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    std::fs::write(&path, lines).map_err(|e| format!("spawn-cmd schreiben: {e}"))?;
    Ok(path)
}

#[cfg(windows)]
fn quote_cmd_arg(s: &str) -> String {
    if s.is_empty() {
        return "\"\"".to_string();
    }
    if !s
        .chars()
        .any(|c| matches!(c, ' ' | '\t' | '"' | '&' | '|' | '<' | '>' | '^' | '%'))
    {
        return s.to_string();
    }
    format!("\"{}\"", s.replace('"', "\"\""))
}

#[cfg(windows)]
fn command_is_login(cmd: &Command) -> bool {
    matches!(
        cmd.get_args()
            .next()
            .map(|a| a.to_string_lossy().into_owned())
            .as_deref(),
        Some("login") | Some("login-all")
    )
}

/// Startet Login im Launcher-Prozess (Hintergrund-Thread). Kein CreateProcess.
#[cfg(windows)]
fn spawn_login_in_process(cmd: &Command) -> Result<(), String> {
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let envs: Vec<(String, String)> = cmd
        .get_envs()
        .filter_map(|(k, v)| {
            v.map(|v| {
                (
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
        })
        .collect();

    if args.first().map(String::as_str) == Some("login-all") {
        return Err("login-all in-process nicht unterstützt".into());
    }
    if args.first().map(String::as_str) != Some("login") {
        return Err("kein login-Kommando".into());
    }

    let brain = flag_value(&args, "--brain").ok_or("login ohne --brain")?;
    let profile_dir = flag_value(&args, "--profile-dir");
    let timeout_secs = flag_value(&args, "--timeout")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(600);
    let force = args.iter().any(|a| a == "--force");

    thread::spawn(move || {
        for (k, v) in &envs {
            // SAFETY: Session-Env nur fuer diesen Login-Thread; Launcher setzt
            // dieselben Keys ohnehin pro Spawn.
            std::env::set_var(k, v);
        }
        let result = (|| -> Result<(), String> {
            let mut backend = WebBrainBackend::from_config(&brain)?;
            if let Some(dir) = profile_dir {
                let path = std::path::PathBuf::from(&dir);
                let _ = std::fs::create_dir_all(&path);
                backend = backend.with_profile_override(path);
            }
            let timeout = Duration::from_secs(timeout_secs);
            if force {
                backend.hold_window_open(timeout)?;
            } else {
                let _ = backend.interactive_login(timeout)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("[launcher] in-process login fehlgeschlagen: {e}");
            webagent_core::session_log::append_meta(
                "launcher_in_process_login",
                json!({ "ok": false, "error": e }),
            );
        } else {
            webagent_core::session_log::append_meta(
                "launcher_in_process_login",
                json!({ "ok": true, "brain": brain }),
            );
        }
    });
    Ok(())
}

#[cfg(windows)]
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

fn write_json(stream: &mut TcpStream, code: u16, value: serde_json::Value) -> Result<(), String> {
    let body = value.to_string();
    write_response(
        stream,
        code,
        "application/json; charset=utf-8",
        body.as_bytes(),
    )
}

fn write_response(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), String> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(body))
        .map_err(|e| format!("Antwort schreiben: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_get_root() {
        let (m, p, _q, b) = parse_request("GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        assert_eq!(m, "GET");
        assert_eq!(p, "/");
        assert!(b.is_empty());
    }

    #[test]
    fn parse_post_json() {
        let raw = "POST /api/chat HTTP/1.1\r\nContent-Length: 18\r\n\r\n{\"brain\":\"chatgpt\"}";
        let (m, p, _q, b) = parse_request(raw).unwrap();
        assert_eq!(m, "POST");
        assert_eq!(p, "/api/chat");
        assert!(b.contains("chatgpt"));
    }

    #[test]
    fn launcher_html_is_embedded() {
        assert!(LAUNCHER_HTML.contains("data-act=\"chat\""));
        assert!(LAUNCHER_HTML.contains(">run</button>"));
        assert!(LAUNCHER_HTML.contains("/api/status"));
        assert!(LAUNCHER_HTML.contains("/api/pool"));
        assert!(!LAUNCHER_HTML.contains("data-act=\"switch\""));
        assert!(LAUNCHER_HTML.contains("/api/info"));
        assert!(LAUNCHER_HTML.contains("/api/update"));
        assert!(LAUNCHER_HTML.contains("btn-info"));
        assert!(LAUNCHER_HTML.contains("btn-update"));
        assert!(
            LAUNCHER_HTML.contains("/api/restart")
                && LAUNCHER_HTML.contains("restartLauncher")
                && LAUNCHER_HTML.contains("Neustart nötig"),
            "Nach Update: „Neustart nötig“ klickbar"
        );
        assert!(!LAUNCHER_HTML.contains("btn-intro"));
        assert!(
            !LAUNCHER_HTML.contains("data-act=\"login\""),
            "kein separater login-Button — Status/Zeile öffnet Slot-Login"
        );
        assert!(
            LAUNCHER_HTML.contains("data-act=\"add\""),
            "+ = leeren Slot oder neuen Account"
        );
        assert!(
            LAUNCHER_HTML.contains("collectPoolSlots")
                && LAUNCHER_HTML.contains("mode: 'slot'")
                && LAUNCHER_HTML.contains("className = 'pool'")
                && LAUNCHER_HTML.contains("type = 'checkbox'"),
            "Checkboxen für Pool + klickbares Slot-Login"
        );
        assert!(LAUNCHER_HTML.contains("mode: 'add'"));
        // Eingeklappt: keine Einzeiler-Mailzeile; Details nur in slot-list.
        assert!(!LAUNCHER_HTML.contains("slotEmailsLine"));
        assert!(LAUNCHER_HTML.contains("slot-list"));
        assert!(
            !LAUNCHER_HTML.contains("class=\"emails\"")
                && !LAUNCHER_HTML.contains("className = 'emails'"),
            "keine eingeklappte Mail-Zusammenfassung"
        );
        assert!(!LAUNCHER_HTML.contains("mode: 'relogin'"));
        assert!(
            LAUNCHER_HTML.contains("status-panel") && LAUNCHER_HTML.contains("status-bar"),
            "Status-Prüfung zeigt Ladebalken"
        );
        assert!(
            LAUNCHER_HTML.contains("status-step") && LAUNCHER_HTML.contains("readStatusStream"),
            "Status-Prüfung zeigt konkreten Prüfvorgang (NDJSON)"
        );
        assert_eq!(STATUS_BRAIN_PARALLEL, 4, "Status-Kaskade max. 4 Brains");
        assert!(
            LAUNCHER_HTML.contains("displaySlotId") && LAUNCHER_HTML.contains("account-"),
            "UI zeigt account-N statt acct-N"
        );
        assert!(
            LAUNCHER_HTML.contains("btn-align")
                && LAUNCHER_HTML.contains("/api/align-accounts")
                && LAUNCHER_HTML.contains("slotDisplayId"),
            "Accounts ausrichten + account-N-Anzeige"
        );
        assert!(
            LAUNCHER_HTML.contains("brain-refresh")
                && LAUNCHER_HTML.contains("loadCachedStatus")
                && LAUNCHER_HTML.contains("STATUS_TTL_MS")
                && LAUNCHER_HTML.contains("/api/slot-email")
                // Pool-Checkbox: cached refresh, kein loadStatus()-Vollscan.
                && LAUNCHER_HTML.contains("pool ' + brainId, false"),
            "pro-Brain-Refresh + TTL-Skip + manuelle E-Mail"
        );
        assert!(
            LAUNCHER_HTML.contains("brain-vis")
                && LAUNCHER_HTML.contains("/api/visibility")
                && LAUNCHER_HTML.contains("visibilityByBrain")
                && LAUNCHER_HTML.contains("👁"),
            "Auge+Checkbox: WebView-Sichtbarkeit neben Reload"
        );
        assert!(
            !LAUNCHER_HTML.contains("Status richtet account-N"),
            "kein Auto-Align-Hinweis mehr im Hint"
        );
        assert!(
            LAUNCHER_HTML.contains("data-act=\"expand\"") && LAUNCHER_HTML.contains("slot-list"),
            "Accounts aufklappbar unter Statuszeile"
        );
        assert!(
            LAUNCHER_HTML.contains("toggleInfo") && LAUNCHER_HTML.contains("setInfoOpen"),
            "Info-Button klappt Panel auf und zu"
        );
        assert!(
            LAUNCHER_HTML.contains("btn-evolve")
                && LAUNCHER_HTML.contains("/api/evolve")
                && LAUNCHER_HTML.contains("start evolving"),
            "zweite Toolbar-Zeile: start evolving"
        );
        assert!(
            EVOLVE_ARGS.contains(&"--suggestions")
                && EVOLVE_ARGS.contains(&"3")
                && EVOLVE_ARGS.contains(&"--top")
                && EVOLVE_ARGS.contains(&"5")
                && EVOLVE_ARGS.contains(&"--consensus-rounds")
                && EVOLVE_ARGS.contains(&"2"),
            "evolve: suggestions 3 / top 5 / consensus-rounds 2"
        );
        assert!(
            !EVOLVE_ARGS.contains(&"--implement"),
            "evolve ohne --implement"
        );
        assert!(
            LAUNCHER_HTML.contains("btn-evolve-history")
                && LAUNCHER_HTML.contains("toggleEvolveHistory")
                && LAUNCHER_HTML.contains("/api/evolve/history"),
            "Historie-Panel togglable wie Info"
        );
        assert!(
            LAUNCHER_HTML.contains("view-messenger")
                && LAUNCHER_HTML.contains("view-settings")
                && LAUNCHER_HTML.contains("btn-settings")
                && LAUNCHER_HTML.contains("btn-messenger")
                && LAUNCHER_HTML.contains("showView('messenger')")
                && LAUNCHER_HTML.contains("/api/agents")
                && LAUNCHER_HTML.contains("Neuer Agent")
                && LAUNCHER_HTML.contains("ag-task")
                && LAUNCHER_HTML.contains("agents-form-dock")
                && LAUNCHER_HTML.contains("agents-chat")
                && LAUNCHER_HTML.contains("chat-log")
                && LAUNCHER_HTML.contains("agentFormFields({ brain: 'auto' })")
                && LAUNCHER_HTML.contains("ag-brain")
                && LAUNCHER_HTML.contains("/api/agents/message")
                && LAUNCHER_HTML.contains("denkt (Tools/Relay)")
                && LAUNCHER_HTML.contains("ag-role")
                && LAUNCHER_HTML.contains("ag-primary")
                && LAUNCHER_HTML.contains("Teamleiter"),
            "Grok-Bot-Messenger: Chat oben, Form unten, Tools + Role/Orchestrator"
        );
    }

    #[test]
    fn build_agent_prompt_includes_task_when_set() {
        let p = build_agent_prompt("coder", "Schreib Rust", "ping");
        assert!(p.contains("coder"), "{p}");
        assert!(p.contains("Schreib Rust"), "{p}");
        assert!(p.contains("ping"), "{p}");
        assert!(p.contains("Rolle Coder"), "{p}");
        assert_eq!(build_agent_prompt("x", "", "nur text"), "nur text");
    }

    #[test]
    fn pipeline_worker_hints_by_name() {
        assert!(pipeline_worker_hint("coder").contains("Coder"));
        assert!(pipeline_worker_hint("Reviewer").contains("REVIEW_OK"));
        assert!(pipeline_worker_hint("github-pfleger").contains("GitHub"));
        assert!(pipeline_worker_hint("dokumentator").contains("CURRENT_WORK"));
        assert!(pipeline_worker_hint("random").is_empty());
    }

    #[test]
    fn reply_grants_review_ok_requires_own_line() {
        assert!(reply_grants_review_ok("REVIEW_OK\n"));
        assert!(reply_grants_review_ok("ok\nREVIEW_OK\nthanks"));
        assert!(reply_grants_review_ok("**REVIEW_OK**"));
        assert!(!reply_grants_review_ok(
            "Findings:\nREVIEW_OK wird verweigert. Keine Ship-Agenten."
        ));
        assert!(!reply_grants_review_ok("kein REVIEW_OK ohne Beleg"));
        assert!(!reply_grants_review_ok(""));
    }

    #[test]
    fn transcript_grants_review_ok_from_peer_reply() {
        let name = format!(
            "orch_gate_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let _ = std::fs::remove_file(transcript_path(&name));
        append_transcript(&name, "peer", "Antwort von reviewer: Diff ok.\n\nREVIEW_OK").unwrap();
        assert!(transcript_grants_review_ok(&name));
        append_transcript(&name, "peer", "Antwort von coder: noch nicht fertig").unwrap();
        // Neueste Reviewer-Zeile bleibt REVIEW_OK (Coder dazwischen zählt nicht).
        assert!(transcript_grants_review_ok(&name));
        append_transcript(
            &name,
            "peer",
            "Antwort von reviewer: Findings:\nNoch nicht.\n",
        )
        .unwrap();
        assert!(
            !transcript_grants_review_ok(&name),
            "neuere Findings müssen älteres REVIEW_OK ungültig machen"
        );
        let _ = std::fs::remove_file(transcript_path(&name));
    }

    #[test]
    fn dispatch_gate_stops_third_identical_blocked_task() {
        let worker = "test_worker_retry_gate";
        let text = "Mini-Schritt A: nur eine Aenderung";
        assert!(dispatch_gate(worker, text).is_ok());
        record_dispatch(worker, text, "BLOCKIERT – Tool-Kontingent erschöpft");
        assert!(dispatch_gate(worker, text).is_ok(), "ein Retry ist erlaubt");
        record_dispatch(worker, text, "BLOCKIERT – Tool-Kontingent erschöpft");
        let err = dispatch_gate(worker, text).unwrap_err();
        assert!(err.contains("Kein weiterer Retry"), "{err}");
        // Andere Aufgabe bleibt frei.
        assert!(dispatch_gate(worker, "Mini-Schritt B").is_ok());
    }

    #[test]
    fn dispatch_gate_allows_retry_after_progress() {
        let worker = "test_worker_retry_ok";
        let text = "Schritt mit Fortschritt";
        record_dispatch(worker, text, "BLOCKIERT");
        record_dispatch(worker, text, "Datei geaendert, cargo test gruen");
        assert!(
            dispatch_gate(worker, text).is_ok(),
            "nach echtem Fortschritt darf erneut gesendet werden"
        );
    }

    #[test]
    fn orchestrator_prompt_enforces_review_before_ship() {
        let p = build_orchestrator_prompt(
            "teamlead",
            "orchestriere",
            "T-1062 umsetzen",
            &["coder".into(), "reviewer".into(), "github".into()],
        );
        assert!(p.contains("Ablauf"), "{p}");
        assert!(p.contains("REVIEW_OK"), "{p}");
        assert!(p.contains("Ohne Review-OK"), "{p}");
        assert!(p.contains("Freigabe-Gates"), "{p}");
        assert!(p.contains("github_pfleger UND dokumentator"), "{p}");
        assert!(p.contains("parallel"), "{p}");
        assert!(p.contains("Zusammenfassung"), "{p}");
        assert!(p.contains("coder"), "{p}");
        assert!(p.contains("message_agent"), "{p}");
        assert!(p.contains("start_autoresearch_self"), "{p}");
        assert!(p.contains("autoresearch_history"), "{p}");
        assert!(p.contains("webagent-windows-x86_64.exe"), "{p}");
    }

    fn worker_call(
        id: &str,
        agent: Option<&str>,
        text: Option<&str>,
    ) -> webagent_core::inference_types::BrowserToolCall {
        let mut arguments = serde_json::Map::new();
        if let Some(agent) = agent {
            arguments.insert("agent".into(), serde_json::Value::String(agent.into()));
        }
        if let Some(text) = text {
            arguments.insert("text".into(), serde_json::Value::String(text.into()));
        }
        webagent_core::inference_types::BrowserToolCall {
            id: id.into(),
            name: "message_agent".into(),
            arguments: serde_json::Value::Object(arguments),
        }
    }

    fn successful_worker(
        _from: &str,
        _worker: &str,
        _text: &str,
    ) -> Result<WorkerTurnResult, WorkerTurnFailure> {
        Ok(WorkerTurnResult {
            reply: "ok".into(),
            transcript: WorkerTranscriptFlags {
                worker_peer: true,
                worker_agent: true,
                sender_peer: true,
            },
        })
    }

    fn test_message_context<'a>(
        peers: &'a [String],
        budget: &'a mut WorkerCallBudget,
        attempts: &'a mut Vec<WorkerCallAttempt>,
        delegations: &'a mut Vec<AgentDelegation>,
    ) -> MessageAgentContext<'a> {
        let attempt_index = attempts.len();
        MessageAgentContext {
            attempt_index,
            peers,
            budget,
            attempts,
            delegations,
            orchestrator_name: "teamleiter",
        }
    }

    #[test]
    fn raw_trace_records_malformed_unknown_and_self_dispatch_without_worker_run() {
        let peers = vec!["rust_coder".to_string()];

        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;
        let malformed = worker_call("call-bad", None, Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &malformed,
            "turn-1",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("agent fehlt"), "{error}");
        assert_eq!(calls, 0);
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].outcome, "denied");
        assert_eq!(attempts[0].phase, "rejected_before_transcript");
        assert_eq!(attempts[0].task_id.as_deref(), Some("SDLC-DOGF-01"));

        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let unknown = worker_call("call-unknown", Some("ghost"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &unknown,
            "turn-2",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            successful_worker,
        )
        .unwrap_err();
        assert!(error.contains("Unbekannter Agent"), "{error}");
        assert_eq!(attempts[0].phase, "unknown_target");

        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let self_call = worker_call("call-self", Some("teamleiter"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &self_call,
            "turn-3",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            successful_worker,
        )
        .unwrap_err();
        assert!(error.contains("Self-Dispatch"), "{error}");
        assert_eq!(attempts[0].phase, "self_dispatch");
    }

    #[test]
    fn normal_mode_cap_counts_started_workers_not_raw_rejected_calls() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(1, false);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;

        let malformed = worker_call("call-bad", None, Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &malformed,
            "turn-normal-cap",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("agent fehlt"), "{error}");
        assert_eq!(calls, 0);
        assert_eq!(budget.started_workers, 0);

        let valid = worker_call("call-valid", Some("rust_coder"), Some("SDLC-DOGF-01"));
        handle_message_agent_call(
            &valid,
            "turn-normal-cap",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(budget.started_workers, 1);

        let capped = worker_call("call-capped", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &capped,
            "turn-normal-cap",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("max_worker_calls=1"), "{error}");
        assert_eq!(calls, 1);
        assert_eq!(attempts[2].phase, "cap_rejected");
    }

    #[test]
    fn failed_worker_consumes_cap_before_at_mention_fallback() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(1, false);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;

        let valid = worker_call("call-failed", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &valid,
            "turn-at-mention-cap",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                Err(WorkerTurnFailure {
                    error: "Provider fehlgeschlagen".into(),
                    phase: "worker_failed",
                    transcript: WorkerTranscriptFlags::default(),
                })
            },
        )
        .unwrap_err();
        assert!(error.contains("Provider"), "{error}");
        assert_eq!(calls, 1);
        assert_eq!(budget.started_workers, 1);
        assert!(delegations.is_empty());

        let error = reserve_at_mention_worker("rust_coder", &mut budget, &delegations).unwrap_err();
        assert!(error.contains("max_worker_calls=1"), "{error}");
        assert_eq!(
            calls, 1,
            "der @Name-Fallback darf nach dem fehlgeschlagenen Worker nicht erneut starten"
        );
    }

    #[test]
    fn ninth_message_agent_attempt_is_denied_and_recorded_without_worker_run() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;

        for index in 0..8 {
            let call = worker_call(
                &format!("call-{index}"),
                Some("rust_coder"),
                Some("SDLC-DOGF-01"),
            );
            handle_message_agent_call(
                &call,
                "turn-cap",
                test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
                |_from, _worker, _text| {
                    calls += 1;
                    successful_worker(_from, _worker, _text)
                },
            )
            .unwrap();
        }
        let ninth = worker_call("call-8", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &ninth,
            "turn-cap",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("max_worker_calls=8"), "{error}");
        assert_eq!(calls, 8, "der neunte Aufruf darf keinen Worker starten");
        assert_eq!(attempts.len(), 9);
        assert_eq!(attempts[8].attempt, 9);
        assert_eq!(attempts[8].outcome, "denied");
        assert_eq!(attempts[8].phase, "cap_rejected");
        assert_eq!(delegations.len(), 8);
    }

    #[test]
    fn denied_worker_attempt_is_terminal_for_following_calls() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;
        let denied = worker_call("call-unknown", Some("ghost"), Some("SDLC-DOGF-01"));
        handle_message_agent_call(
            &denied,
            "turn-denied",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        let next = worker_call("call-next", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &next,
            "turn-denied",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("terminal_after_failure"), "{error}");
        assert_eq!(calls, 0);
        assert_eq!(attempts[1].outcome, "denied");
        assert_eq!(attempts[1].phase, "terminal_after_failure");
    }

    #[test]
    fn failed_worker_is_terminal_and_next_attempt_is_recorded_as_denied() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut calls = 0usize;
        let first = worker_call("call-fail", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &first,
            "turn-fail",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                Err(WorkerTurnFailure {
                    error: "Provider fehlgeschlagen".into(),
                    phase: "worker_failed",
                    transcript: WorkerTranscriptFlags {
                        worker_peer: true,
                        worker_agent: false,
                        sender_peer: false,
                    },
                })
            },
        )
        .unwrap_err();
        assert!(error.contains("Provider"), "{error}");
        assert_eq!(attempts[0].outcome, "failed");

        let second = worker_call("call-after-fail", Some("reviewer"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &second,
            "turn-fail",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            |_from, _worker, _text| {
                calls += 1;
                successful_worker(_from, _worker, _text)
            },
        )
        .unwrap_err();
        assert!(error.contains("terminal_after_failure"), "{error}");
        assert_eq!(
            calls, 1,
            "nach Workerfehler darf kein weiterer Worker laufen"
        );
        assert_eq!(attempts[1].outcome, "denied");
        assert_eq!(attempts[1].phase, "terminal_after_failure");
    }

    #[test]
    fn local_only_identity_denial_is_traced_and_ends_the_turn() {
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();

        let call = worker_call("call-identity", Some("rust_coder"), Some("SDLC-DOGF-01"));
        let error = deny_message_agent_for_identity(
            &call,
            "turn-identity",
            &mut attempts,
            &mut budget,
            "planer",
        );
        assert!(error.contains("local_only_denied"), "{error}");
        assert_eq!(attempts.len(), 1, "jeder Versuch muss getrackt werden");
        assert_eq!(attempts[0].outcome, "denied");
        assert_eq!(attempts[0].phase, "identity_not_permitted");

        // Der verweigerte Versuch zaehlt als Fehlschlag: Folgeaufrufe sind
        // terminale Verweigerungen.
        let second = worker_call("call-identity-2", Some("reviewer"), Some("SDLC-DOGF-01"));
        let error = handle_message_agent_call(
            &second,
            "turn-identity",
            test_message_context(&peers, &mut budget, &mut attempts, &mut delegations),
            successful_worker,
        )
        .unwrap_err();
        assert!(error.contains("terminal_after_failure"), "{error}");
        assert_eq!(attempts[1].outcome, "denied");
        assert_eq!(attempts[1].phase, "terminal_after_failure");
    }

    #[test]
    fn local_only_batch_traces_success_failure_and_terminal_call_without_next_relay() {
        use webagent_core::inference_types::TOOL_ENVELOPE;

        let calls = serde_json::json!({
            "tool_calls": [
                {"id":"call-one","name":"message_agent","arguments":{"agent":"rust_coder","text":"SDLC-DOGF-01"}},
                {"id":"call-two","name":"message_agent","arguments":{"agent":"rust_coder","text":"SDLC-DOGF-01"}},
                {"id":"call-three","name":"message_agent","arguments":{"agent":"rust_coder","text":"SDLC-DOGF-01"}}
            ]
        });
        let envelope = format!("```text\n{TOOL_ENVELOPE}\n{calls}\n```");
        let peers = vec!["rust_coder".to_string()];
        let mut budget = WorkerCallBudget::new(8, true);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut worker_runs = 0usize;
        let mut handler = |call: &webagent_core::inference_types::BrowserToolCall| {
            let attempt_index = attempts.len();
            handle_message_agent_call(
                call,
                "turn-batch-e2e",
                MessageAgentContext {
                    attempt_index,
                    peers: &peers,
                    budget: &mut budget,
                    attempts: &mut attempts,
                    delegations: &mut delegations,
                    orchestrator_name: "teamleiter",
                },
                |_from, _worker, _text| {
                    worker_runs += 1;
                    if worker_runs == 1 {
                        successful_worker(_from, _worker, _text)
                    } else {
                        Err(WorkerTurnFailure {
                            error: "Provider fehlgeschlagen".into(),
                            phase: "worker_failed",
                            transcript: WorkerTranscriptFlags {
                                worker_peer: true,
                                worker_agent: false,
                                sender_peer: false,
                            },
                        })
                    }
                },
            )
        };
        let tools = vec![webagent_api::agent_tools::message_agent_tool()];
        let mut relay_calls = 0usize;
        let result = webagent_api::agent_tools::run_managed_tool_turn_with_request_and_relay(
            webagent_api::agent_tools::ManagedTurnRequest {
                brain: "gemini",
                user_prompt: "SDLC-DOGF-01",
                headless: true,
                tools: &tools,
                max_rounds: 4,
                resume_url: None,
                custom: Some(&mut handler),
                stop_on_custom_error: true,
            },
            |_brain, _prompt, _headless, _resume| {
                relay_calls += 1;
                Ok(webagent_api::relay::AgentRelayOutcome {
                    text: envelope.clone(),
                    session_url: None,
                })
            },
        );

        assert!(
            result.is_err(),
            "terminaler Workerfehler muss den Turn beenden"
        );
        assert_eq!(
            relay_calls, 1,
            "nach dem Fehler darf keine Provider-Runde folgen"
        );
        assert_eq!(
            worker_runs, 2,
            "der terminale Call darf keinen Worker starten"
        );
        assert_eq!(
            attempts.len(),
            3,
            "alle Calls des Batches muessen getractet sein"
        );
        assert_eq!(attempts[0].phase, "worker_completed");
        assert_eq!(attempts[1].phase, "worker_failed");
        assert_eq!(attempts[2].phase, "terminal_after_failure");
        assert_eq!(attempts[2].outcome, "denied");
    }

    #[test]
    fn normal_mode_worker_error_remains_provider_observable() {
        use webagent_core::inference_types::TOOL_ENVELOPE;

        let calls = serde_json::json!({
            "tool_calls": [
                {"id":"call-failed","name":"message_agent","arguments":{"agent":"rust_coder","text":"SDLC-DOGF-01"}}
            ]
        });
        let envelope = format!("```text\n{TOOL_ENVELOPE}\n{calls}\n```");
        let continue_calls = serde_json::json!({
            "tool_calls": [
                {"id":"call-review","name":"message_agent","arguments":{"agent":"reviewer","text":"SDLC-DOGF-01"}},
                {"id":"call-github","name":"message_agent","arguments":{"agent":"github_pfleger","text":"SDLC-DOGF-01"}},
                {"id":"call-docs","name":"message_agent","arguments":{"agent":"dokumentator","text":"SDLC-DOGF-01"}}
            ]
        });
        let continue_envelope = format!("```text\n{TOOL_ENVELOPE}\n{continue_calls}\n```");
        let peers = vec![
            "rust_coder".to_string(),
            "reviewer".to_string(),
            "github_pfleger".to_string(),
            "dokumentator".to_string(),
        ];
        let mut budget = WorkerCallBudget::new(12, false);
        let mut attempts = Vec::new();
        let mut delegations = Vec::new();
        let mut handler = |call: &webagent_core::inference_types::BrowserToolCall| {
            let attempt_index = attempts.len();
            handle_message_agent_call(
                call,
                "turn-normal",
                MessageAgentContext {
                    attempt_index,
                    peers: &peers,
                    budget: &mut budget,
                    attempts: &mut attempts,
                    delegations: &mut delegations,
                    orchestrator_name: "teamleiter",
                },
                |_from, worker, _text| {
                    if worker.eq_ignore_ascii_case("rust_coder") {
                        Err(WorkerTurnFailure {
                            error: "normaler Workerfehler".into(),
                            phase: "worker_failed",
                            transcript: WorkerTranscriptFlags::default(),
                        })
                    } else if worker.eq_ignore_ascii_case("reviewer") {
                        Ok(WorkerTurnResult {
                            reply: "REVIEW_OK".into(),
                            transcript: WorkerTranscriptFlags {
                                worker_peer: true,
                                worker_agent: true,
                                sender_peer: true,
                            },
                        })
                    } else {
                        successful_worker(_from, worker, _text)
                    }
                },
            )
        };
        let tools = vec![webagent_api::agent_tools::message_agent_tool()];
        let mut relay_calls = 0usize;
        let mut relay_prompts = Vec::new();
        let result = webagent_api::agent_tools::run_managed_tool_turn_with_request_and_relay(
            webagent_api::agent_tools::ManagedTurnRequest {
                brain: "gemini",
                user_prompt: "SDLC-DOGF-01",
                headless: true,
                tools: &tools,
                max_rounds: 3,
                resume_url: None,
                custom: Some(&mut handler),
                stop_on_custom_error: false,
            },
            |_brain, prompt, _headless, _resume| {
                relay_calls += 1;
                relay_prompts.push(prompt.to_string());
                if relay_calls == 1 {
                    Ok(webagent_api::relay::AgentRelayOutcome {
                        text: envelope.clone(),
                        session_url: None,
                    })
                } else if relay_calls == 2 {
                    Ok(webagent_api::relay::AgentRelayOutcome {
                        text: continue_envelope.clone(),
                        session_url: None,
                    })
                } else {
                    Ok(webagent_api::relay::AgentRelayOutcome {
                        text: "pipeline abgeschlossen".into(),
                        session_url: None,
                    })
                }
            },
        )
        .expect("Normalmodus muss den Workerfehler als Tool-Beobachtung weiterreichen");

        assert_eq!(result.reply, "pipeline abgeschlossen");
        assert_eq!(relay_calls, 3);
        assert!(relay_prompts[1].contains("tool_error"));
        assert_eq!(attempts.len(), 4);
        assert_eq!(attempts[0].outcome, "failed");
        assert_eq!(attempts[1].outcome, "success");
        assert_eq!(attempts[2].outcome, "success");
        assert_eq!(attempts[3].outcome, "success");
    }

    #[test]
    fn local_only_route_lock_keeps_only_controlled_message_and_read_routes() {
        for (method, path) in [
            ("POST", "/api/login"),
            ("POST", "/api/login-all"),
            ("POST", "/api/agents"),
            ("POST", "/api/chat"),
            ("POST", "/api/restart"),
            ("POST", "/api/evolve"),
            ("POST", "/api/update"),
            ("GET", "/api/info"),
            ("GET", "/api/update/check"),
            ("GET", "/api/evolve/history"),
            ("DELETE", "/api/agents/teamleiter"),
        ] {
            assert!(
                local_only_forbidden_route(method, path),
                "Local-only liess {method} {path} durch"
            );
        }
        for (method, path) in [
            ("POST", "/api/agents/message"),
            ("GET", "/api/agents"),
            ("GET", "/api/agents/transcript"),
            ("GET", "/api/status"),
        ] {
            assert!(
                !local_only_forbidden_route(method, path),
                "Local-only sperrte erlaubten Controllerroute {method} {path}"
            );
        }
    }

    #[test]
    fn local_only_orchestrator_tool_set_omits_discovery_tools() {
        let local: Vec<String> = orchestrator_tool_set(true, "teamleiter")
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(
            local,
            vec!["read", "bash", "edit", "write", "message_agent"]
        );
        assert!(!local.iter().any(|name| name.contains("autoresearch")));

        let other_local: Vec<String> = orchestrator_tool_set(true, "other_lead")
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(other_local, vec!["read", "bash", "edit", "write"]);
        assert!(!other_local.iter().any(|name| name == "message_agent"));

        let normal: Vec<String> = orchestrator_tool_set(false, "other_lead")
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert!(normal.contains(&"message_agent".to_string()));
        assert!(normal.contains(&"start_autoresearch_self".to_string()));
        assert!(normal.contains(&"autoresearch_history".to_string()));
        assert!(LOCAL_ONLY_POLICY.contains("--offline"));
        assert!(LOCAL_ONLY_POLICY.contains("cargo fmt"));
        assert!(LOCAL_ONLY_POLICY.contains("ohne --offline"));
        assert!(!LOCAL_ONLY_POLICY.contains("start_autoresearch_self"));
    }

    #[test]
    fn canonical_worker_call_marker_uses_runtime_observation() {
        let reply = canonicalize_worker_calls_marker(
            "HEAD=abc\nWORKER_CALLS_USED=99\nWORKER_CALLS_USED=９\nREVIEW_OK",
            3,
        );
        assert!(reply.contains("WORKER_CALLS_USED=3"), "{reply}");
        assert!(!reply.contains("WORKER_CALLS_USED=99"), "{reply}");
        assert!(!reply.contains("WORKER_CALLS_USED=９"), "{reply}");
        assert!(reply.contains("REVIEW_OK"), "{reply}");
    }

    #[test]
    fn agent_transcript_roundtrip() {
        let name = format!("msg-{}", std::process::id());
        let _ = delete_agent(&name);
        let _ = std::fs::remove_file(transcript_path(&name));
        save_agent_json(&format!(
            r#"{{"name":"{name}","task":"ping","brain":"auto"}}"#
        ))
        .unwrap();
        append_transcript(&name, "user", "hallo").unwrap();
        append_transcript(&name, "agent", "hi").unwrap();
        let msgs = load_transcript(&name).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].get("role").and_then(|v| v.as_str()), Some("user"));
        assert_eq!(msgs[1].get("text").and_then(|v| v.as_str()), Some("hi"));
        let _ = delete_agent(&name);
    }

    #[test]
    fn agent_session_url_roundtrip_and_brain_gate() {
        let name = format!("sess-{}", std::process::id());
        let _ = delete_agent(&name);
        save_agent_json(&format!(
            r#"{{"name":"{name}","task":"ping","brain":"auto"}}"#
        ))
        .unwrap();
        let durable = "https://chatgpt.com/c/abcdef12-3456-7890-abcd-ef1234567890";
        save_agent_session_url(&name, "chatgpt", durable);
        let sess = load_agent_session(&name, "chatgpt").expect("session");
        assert_eq!(sess.url, durable);
        assert!(!sess.slot.is_empty(), "slot muss mitgespeichert sein");
        assert!(
            load_agent_session(&name, "claude").is_none(),
            "anderes Brain darf Session nicht laden"
        );
        save_agent_session_url(&name, "chatgpt", "https://chatgpt.com/");
        assert_eq!(
            load_agent_session(&name, "chatgpt").map(|s| s.url),
            Some(durable.to_string()),
            "nicht-durable URL darf gespeicherte Session nicht überschreiben"
        );
        let resume = prepare_agent_resume(&name, "chatgpt");
        assert_eq!(resume.as_deref(), Some(durable));
        let listed = list_agents().unwrap();
        assert!(listed
            .iter()
            .any(|a| a.get("name").and_then(|v| v.as_str()) == Some(name.as_str())));
        assert!(
            !listed
                .iter()
                .any(|a| a.get("url").and_then(|v| v.as_str()) == Some(durable)),
            "session.json nicht als Agent-Spec gelistet"
        );
        let _ = delete_agent(&name);
        assert!(
            load_agent_session(&name, "chatgpt").is_none(),
            "delete_agent räumt session.json auf"
        );
    }

    #[test]
    fn agent_message_turn_validates_before_relay() {
        let err = agent_message_turn("{}").unwrap_err();
        assert!(err.contains("agent"), "{err}");
        let err = agent_message_turn(r#"{"agent":"x"}"#).unwrap_err();
        assert!(err.contains("text"), "{err}");
        let missing = format!("no-agent-{}", std::process::id());
        let err =
            agent_message_turn(&format!(r#"{{"agent":"{missing}","text":"hi"}}"#)).unwrap_err();
        assert!(err.contains("nicht gefunden"), "{err}");
    }

    fn launcher_http_exchange(request: &str) -> String {
        use std::io::Read;
        let listener = TcpListener::bind("127.0.0.1:0").expect("launcher test bind");
        let addr = listener.local_addr().expect("local_addr");
        let exe = std::env::current_exe().expect("current_exe");
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            handle_connection(&mut stream, &exe).expect("handle_connection");
        });
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("read timeout");
        stream.write_all(request.as_bytes()).expect("write");
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&buf[..header_end]);
                        let body_start = header_end + 4;
                        if let Some(cl) = headers.lines().find_map(|l| {
                            let l = l.to_ascii_lowercase();
                            l.strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        }) {
                            if buf.len() >= body_start + cl {
                                break;
                            }
                        }
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(e) => panic!("read: {e}"),
            }
        }
        worker.join().expect("join");
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn launcher_post_agents_message_http_rejects_unknown_agent() {
        let missing = format!("http-missing-{}", std::process::id());
        let body = format!(r#"{{"agent":"{missing}","text":"ping"}}"#);
        let req = format!(
            "POST /api/agents/message HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let resp = launcher_http_exchange(&req);
        assert!(resp.starts_with("HTTP/1.1 502"), "{resp}");
        assert!(resp.contains("nicht gefunden"), "{resp}");
    }

    #[test]
    fn launcher_get_agents_transcript_http() {
        let name = format!("http-tr-{}", std::process::id());
        let _ = delete_agent(&name);
        let _ = std::fs::remove_file(transcript_path(&name));
        save_agent_json(&format!(r#"{{"name":"{name}","task":"","brain":"auto"}}"#)).unwrap();
        append_transcript(&name, "user", "a").unwrap();
        append_transcript(&name, "agent", "b").unwrap();
        let req =
            format!("GET /api/agents/transcript?agent={name} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        let resp = launcher_http_exchange(&req);
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(resp.contains("user") && resp.contains("b"), "{resp}");
        let _ = delete_agent(&name);
    }

    #[test]
    fn sanitize_agent_filename_keeps_safe_chars() {
        assert_eq!(sanitize_agent_filename("coder"), "coder");
        assert_eq!(sanitize_agent_filename("my agent!"), "my_agent_");
    }

    #[test]
    fn agents_api_persists_name_task_brain_auto() {
        let name = format!("t1059-{}", std::process::id());
        let _ = delete_agent(&name);
        let saved = save_agent_json(&format!(
            r#"{{"name":"{name}","task":"Bau den Messenger","brain":"auto"}}"#
        ))
        .expect("save");
        assert_eq!(saved, name);
        let list = list_agents().expect("list");
        let found = list
            .iter()
            .find(|a| a.get("name").and_then(|v| v.as_str()) == Some(name.as_str()))
            .expect("agent in list");
        assert_eq!(
            found.get("task").and_then(|v| v.as_str()),
            Some("Bau den Messenger")
        );
        assert_eq!(found.get("brain").and_then(|v| v.as_str()), Some("auto"));
        assert_eq!(found.get("role").and_then(|v| v.as_str()), Some("worker"));
        let msg = delete_agent(&name).expect("delete");
        assert!(msg.contains(&name), "{msg}");
        let list2 = list_agents().expect("list after delete");
        assert!(list2
            .iter()
            .all(|a| a.get("name").and_then(|v| v.as_str()) != Some(name.as_str())));
    }

    #[test]
    fn agents_api_persists_orchestrator_primary() {
        let lead = format!("lead-{}", std::process::id());
        let other = format!("lead2-{}", std::process::id());
        let _ = delete_agent(&lead);
        let _ = delete_agent(&other);
        save_agent_json(&format!(
            r#"{{"name":"{lead}","task":"orchestriere","brain":"auto","role":"orchestrator","primary":true}}"#
        ))
        .unwrap();
        save_agent_json(&format!(
            r#"{{"name":"{other}","task":"auch lead","brain":"auto","role":"orchestrator","primary":true}}"#
        ))
        .unwrap();
        let list = list_agents().unwrap();
        let a = list
            .iter()
            .find(|x| x.get("name").and_then(|v| v.as_str()) == Some(lead.as_str()))
            .unwrap();
        let b = list
            .iter()
            .find(|x| x.get("name").and_then(|v| v.as_str()) == Some(other.as_str()))
            .unwrap();
        assert_eq!(a.get("role").and_then(|v| v.as_str()), Some("orchestrator"));
        assert_eq!(a.get("primary").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(b.get("primary").and_then(|v| v.as_bool()), Some(true));
        let _ = delete_agent(&lead);
        let _ = delete_agent(&other);
    }

    #[test]
    fn normalize_agent_role_aliases() {
        assert_eq!(normalize_agent_role(Some("TeamLead")), "orchestrator");
        assert_eq!(normalize_agent_role(Some("worker")), "worker");
        assert_eq!(normalize_agent_role(None), "worker");
    }

    #[test]
    fn display_slot_id_renames_acct_prefix() {
        assert_eq!(display_slot_id("acct-1"), "account-1");
        assert_eq!(display_slot_id("acct-12"), "account-12");
        assert_eq!(display_slot_id("primary"), "primary");
    }

    #[test]
    fn summarize_self_research_extracts_consensus_and_top1() {
        let body = "Swarm-Selbstbewertung: 6/8 Brains.\n\
Abstimmung: 1 Runde(n), Konsens=true, Platz-1-Anteil=100%.\n\n\
## Rangliste\n\
1. [30 Punkte, 6 Stimmen] Timeout-Gate bauen.\n\
2. [10 Punkte, 2 Stimmen] Anderes.\n";
        let (outcome, top1) = summarize_self_research_body(body);
        assert!(outcome.contains("Konsens=true"), "{outcome}");
        assert_eq!(top1, "Timeout-Gate bauen.");
    }

    #[cfg(windows)]
    #[test]
    fn spawn_script_keeps_program_args_and_env() {
        let mut cmd = Command::new(r"C:\fake\webagent.exe");
        cmd.args(["login", "--brain", "mistral", "--account", "acct-2"]);
        cmd.env("WEBAGENT_KEEP_WINDOWS_VISIBLE", "1");
        cmd.env("WEBAGENT_USE_SHARED_BROWSER", "0");

        let script = write_spawn_cmd_script(&cmd).expect("script");
        let body = std::fs::read_to_string(&script).expect("read script");
        let _ = std::fs::remove_file(&script);
        assert!(body.contains("set WEBAGENT_KEEP_WINDOWS_VISIBLE=1"));
        assert!(body.contains("set WEBAGENT_USE_SHARED_BROWSER=0"));
        assert!(
            body.contains(r#"start "" "C:\fake\webagent.exe""#)
                || body.contains(r#"start "" C:\fake\webagent.exe"#)
        );
        assert!(body.contains("login"));
        assert!(body.contains("mistral"));
        assert!(body.contains("acct-2"));
        assert_eq!(
            quote_cmd_arg(r"C:\path with space\a.exe"),
            r#""C:\path with space\a.exe""#
        );
    }
}
