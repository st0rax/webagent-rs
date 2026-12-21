//! HTTP-API der lokalen Web-UI (T-202 / T-301).
//!
//! Sitzt auf [`SessionService`] / [`EventStream`] und `doctor`. Chat (T-301)
//! treibt ein persistentes Brain pro UI-Sitzung; Unit-Tests injizieren FakeBrain
//! und starten keinen Browser.

use crate::group_run::{run_group, stub_respond, GroupRegistry, GroupSpec};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use webagent_api::session::{SessionEvent, SessionHandle, SessionService, Since};
use webagent_api::source_scope::{parse_quelle_args, QuelleCommand, QuelleSpec};
use webagent_core::brain::{BrainBackend, SessionState};
use webagent_transport::browser::WebBrainBackend;

/// Factory fuer das Brain einer UI-Sitzung. Produktion: offscreen WebView (Reveal bei Bedarf).
/// Tests: FakeBrain, nie ein echter Browser.
type ChatFactory = Arc<dyn Fn(&str) -> Result<Box<dyn BrainBackend + Send>, String> + Send + Sync>;

struct LiveBrain {
    brain: Box<dyn BrainBackend + Send>,
    started: bool,
    composer_opened: bool,
}

struct SessionChat {
    live: Mutex<LiveBrain>,
    cancel: AtomicBool,
    generating: AtomicBool,
}

/// Gemeinsamer Zustand eines UI-Prozesses.
pub struct UiState {
    pub sessions: SessionService,
    pub groups: GroupRegistry,
    chats: Arc<Mutex<HashMap<String, Arc<SessionChat>>>>,
    factory: ChatFactory,
}

impl Clone for UiState {
    fn clone(&self) -> Self {
        Self {
            sessions: self.sessions.clone(),
            groups: self.groups.clone(),
            chats: Arc::clone(&self.chats),
            factory: Arc::clone(&self.factory),
        }
    }
}

impl std::fmt::Debug for UiState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiState")
            .field("sessions", &self.sessions)
            .field("groups", &self.groups)
            .finish_non_exhaustive()
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self::with_chat_factory(production_chat_factory)
    }
}

impl UiState {
    /// Injizierbare Brain-Factory (Tests: FakeBrain; Produktion: WebBrainBackend).
    pub fn with_chat_factory<F>(factory: F) -> Self
    where
        F: Fn(&str) -> Result<Box<dyn BrainBackend + Send>, String> + Send + Sync + 'static,
    {
        Self {
            sessions: SessionService::new(),
            groups: GroupRegistry::default(),
            chats: Arc::new(Mutex::new(HashMap::new())),
            factory: Arc::new(factory),
        }
    }
}

fn production_chat_factory(brain_id: &str) -> Result<Box<dyn BrainBackend + Send>, String> {
    let backend = WebBrainBackend::from_config(brain_id)?;
    Ok(Box::new(backend))
}

/// Streaming-Ingest: Claude liefert Ersatz-DOM-Snapshots, FakeBrain Chunks
/// oder wachsende Prefixe. `last_snapshot` ist die letzte **volle bereinigte**
/// Antwort — nie die Konkatenation aller Polls.
#[derive(Debug, Default)]
struct StreamDeltaIngest {
    last_snapshot: String,
    last_emitted: String,
}

impl StreamDeltaIngest {
    fn push(&mut self, raw_snapshot: &str) -> Option<String> {
        let cleaned = webagent_core::observer::chat_answer_text(raw_snapshot);
        if cleaned.is_empty() {
            return None;
        }
        if cleaned == self.last_snapshot {
            return None;
        }
        if let Some(suffix) = cleaned.strip_prefix(self.last_snapshot.as_str()) {
            if suffix.is_empty() {
                return None;
            }
            if suffix == self.last_emitted {
                return None;
            }
            let delta = suffix.to_string();
            self.last_snapshot = cleaned;
            self.last_emitted = delta.clone();
            return Some(delta);
        }
        // Kuerzerer Snapshot: veralteter Poll.
        if self.last_snapshot.starts_with(&cleaned) {
            return None;
        }
        // Kein Prefix: Ersatz-Snapshot (Claude) oder FakeBrain-Chunk.
        if self.last_emitted.is_empty()
            || cleaned == self.last_emitted
            || cleaned.contains(self.last_emitted.as_str())
        {
            if cleaned == self.last_emitted {
                self.last_snapshot = cleaned;
                return None;
            }
            let delta = if self.last_snapshot.is_empty() {
                cleaned.clone()
            } else if let Some(suffix) = cleaned.strip_prefix(self.last_emitted.as_str()) {
                if suffix.is_empty() {
                    self.last_snapshot = cleaned;
                    return None;
                }
                suffix.to_string()
            } else {
                cleaned.clone()
            };
            if delta.is_empty() || delta == self.last_emitted {
                self.last_snapshot = cleaned;
                return None;
            }
            self.last_snapshot = cleaned;
            self.last_emitted = delta.clone();
            return Some(delta);
        }
        // FakeBrain-Chunk: an last_snapshot anhaengen.
        if cleaned == self.last_emitted {
            return None;
        }
        self.last_snapshot.push_str(&cleaned);
        self.last_emitted = cleaned.clone();
        Some(cleaned)
    }
}

fn composer_missing(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("composer-feld nicht gefunden") || lower.contains("composer not found")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl ApiResponse {
    fn json(status: u16, value: Value) -> Self {
        let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            content_type: "application/json",
            body,
        }
    }
}

#[derive(Deserialize, Default)]
struct NewSession {
    #[serde(default)]
    brain: String,
    #[serde(default)]
    task: String,
}

#[derive(Deserialize, Default)]
struct ChatBody {
    #[serde(default)]
    text: String,
}

#[derive(Deserialize, Default)]
struct UploadBody {
    #[serde(default)]
    filename: String,
}

#[derive(Deserialize, Default)]
struct SourceBody {
    #[serde(default)]
    brain: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    save: bool,
}

#[derive(Deserialize, Default)]
struct NewGroup {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    brains: Vec<String>,
}

#[derive(Deserialize, Default)]
struct GroupRunBody {
    #[serde(default)]
    task: String,
    #[serde(default)]
    rounds: u32,
    #[serde(default)]
    leader: String,
}

#[derive(Deserialize, Default)]
struct QuelleBody {
    #[serde(default)]
    session: String,
    #[serde(default)]
    brain: String,
    #[serde(default)]
    spec: String,
    #[serde(default)]
    save: bool,
    #[serde(default)]
    line: String,
}

/// Routet eine UI-API-Anfrage. Statische Assets bleiben in `web_ui::lookup`.
pub fn dispatch(method: &str, path: &str, query: &str, body: &str, state: &UiState) -> ApiResponse {
    let method = method.to_ascii_uppercase();
    match (method.as_str(), path) {
        ("GET", "/api/health/brains") => health_brains(),
        ("GET", "/api/capability") => capability_all(),
        ("GET", "/api/sessions") => list_sessions(state),
        ("POST", "/api/sessions") => create_session(state, body),
        ("GET", "/api/sources") => list_sources(state, query),
        ("POST", "/api/quelle") => post_quelle(state, query, body),
        ("GET", "/api/groups") => list_groups(state),
        ("POST", "/api/groups") => create_group(state, body),
        ("GET", p) if p.starts_with("/api/capability/") => {
            capability_one(p.trim_start_matches("/api/capability/"))
        }
        _ => route_group(method.as_str(), path, body, state)
            .or_else(|| route_session(method.as_str(), path, query, body, state))
            .or_else(|| route_brain(method.as_str(), path, state))
            .unwrap_or_else(|| ApiResponse::json(404, json!({"error": "not_found"}))),
    }
}

fn route_brain(method: &str, path: &str, state: &UiState) -> Option<ApiResponse> {
    let rest = path.strip_prefix("/api/brains/")?;
    let (id, action) = rest.split_once('/')?;
    if id.is_empty() || action.is_empty() {
        return None;
    }
    if method != "POST" {
        return Some(ApiResponse::json(
            405,
            json!({"error": "method_not_allowed"}),
        ));
    }
    Some(match action {
        "show" => brain_visibility(state, id, true),
        "hide" => brain_visibility(state, id, false),
        _ => ApiResponse::json(404, json!({"error": "not_found"})),
    })
}

fn brain_visibility(state: &UiState, brain_id: &str, show: bool) -> ApiResponse {
    let action = if show { "show" } else { "hide" };
    // 1) Aktive UI-Session mit diesem Brain (eigener Runtime-Pfad).
    {
        let map = state.chats.lock().unwrap();
        for chat in map.values() {
            let Ok(mut live) = chat.live.try_lock() else {
                continue;
            };
            if !live.started {
                continue;
            }
            if !live.brain.brain_id().eq_ignore_ascii_case(brain_id) {
                continue;
            }
            let result = if show {
                live.brain.reveal_onscreen()
            } else {
                live.brain.park_offscreen()
            };
            return match result {
                Ok(()) => ApiResponse::json(
                    200,
                    json!({"ok": true, "brain": brain_id, "action": action, "via": "session"}),
                ),
                Err(error) => ApiResponse::json(502, json!({"error": error, "via": "session"})),
            };
        }
    }
    // 2) Shared-/gekapselter Pool (nur mit webview + offenem Tab).
    #[cfg(feature = "webview")]
    {
        let pool_result = webagent_transport::browser_pool::BrowserPool::global()
            .lock()
            .map_err(|_| "BrowserPool-Sperre verloren".to_string())
            .and_then(|mut pool| {
                if show {
                    pool.reveal_brain(brain_id)
                } else {
                    pool.park_brain(brain_id)
                }
            });
        match pool_result {
            Ok(()) => ApiResponse::json(
                200,
                json!({"ok": true, "brain": brain_id, "action": action, "via": "pool"}),
            ),
            Err(error) => ApiResponse::json(
                404,
                json!({
                    "error": error,
                    "hint": "kein laufendes Brain-Fenster; UI-Chat starten oder Shared-Pool nutzen"
                }),
            ),
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = state;
        ApiResponse::json(
            501,
            json!({"error": "webview feature nicht aktiv", "action": action, "brain": brain_id}),
        )
    }
}

fn route_session(
    method: &str,
    path: &str,
    query: &str,
    body: &str,
    state: &UiState,
) -> Option<ApiResponse> {
    let rest = path.strip_prefix("/api/sessions/")?;
    let (id, tail) = match rest.split_once('/') {
        Some((id, rest)) => (id, rest),
        None => (rest, ""),
    };
    if id.is_empty() {
        return None;
    }
    Some(match (method, tail) {
        ("GET", "") => get_session(state, id),
        ("POST", "chat") => chat(state, id, body),
        ("POST", "stop") => stop(state, id),
        ("GET", "events") => events(state, id, query),
        ("POST", "upload") => upload(state, id, body),
        ("GET", "source") => get_source(state, id),
        ("POST", "source") => set_source(state, id, body),
        _ => ApiResponse::json(404, json!({"error": "not_found"})),
    })
}

fn health_brains() -> ApiResponse {
    let brains = webagent_core::config::brains();
    let runs_dir = webagent_core::config::runs_dir()
        .to_string_lossy()
        .to_string();
    let report = webagent_core::doctor::run_doctor(None, Some(&brains), &runs_dir, None, None);
    ApiResponse::json(
        200,
        json!({
            "ok": report.ok(),
            "timestamp": report.timestamp,
            "healthy": report.healthy_brain_ids(),
            "unhealthy": report.unhealthy_brain_ids(),
            "brains": report.brains,
        }),
    )
}

fn capability_all() -> ApiResponse {
    let levels: Vec<Value> = webagent_core::capability::levels_all()
        .into_iter()
        .map(|lvl| {
            json!({
                "brain_id": lvl.brain_id,
                "surveyed": lvl.surveyed,
                "available": lvl.available,
                "have": lvl.have,
            })
        })
        .collect();
    ApiResponse::json(200, json!({ "brains": levels }))
}

fn capability_one(brain: &str) -> ApiResponse {
    if brain.is_empty() {
        return ApiResponse::json(404, json!({"error": "not_found"}));
    }
    let lvl = webagent_core::capability::level_of(brain);
    ApiResponse::json(
        200,
        json!({
            "brain_id": lvl.brain_id,
            "surveyed": lvl.surveyed,
            "available": lvl.available,
            "have": lvl.have,
        }),
    )
}

fn list_sessions(state: &UiState) -> ApiResponse {
    ApiResponse::json(200, json!({ "sessions": state.sessions.list() }))
}

fn create_session(state: &UiState, body: &str) -> ApiResponse {
    let parsed: NewSession = serde_json::from_str(body).unwrap_or_default();
    if parsed.brain.trim().is_empty() {
        return ApiResponse::json(400, json!({"error": "brain_required"}));
    }
    let run_id = format!(
        "ui-{}",
        webagent_core::now_rfc3339()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
    );
    match state
        .sessions
        .start(&run_id, parsed.brain.trim(), parsed.task.trim())
    {
        Ok(handle) => {
            let _ = handle.push(SessionEvent::Started {
                run_id: run_id.clone(),
                brain: parsed.brain.trim().to_string(),
                task: parsed.task.trim().to_string(),
            });
            ApiResponse::json(
                201,
                serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
            )
        }
        Err(error) => ApiResponse::json(409, json!({"error": error})),
    }
}

fn get_session(state: &UiState, id: &str) -> ApiResponse {
    match state.sessions.snapshot(id) {
        Some(snap) => ApiResponse::json(200, serde_json::to_value(snap).unwrap_or(json!({}))),
        None => ApiResponse::json(404, json!({"error": "session_not_found"})),
    }
}

fn chat(state: &UiState, id: &str, body: &str) -> ApiResponse {
    let Some(handle) = state.sessions.get(id) else {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    };
    if handle.is_done() {
        return ApiResponse::json(409, json!({"error": "session_done"}));
    }
    let parsed: ChatBody = serde_json::from_str(body).unwrap_or_default();
    let text = parsed.text.trim();
    if text.is_empty() {
        return ApiResponse::json(400, json!({"error": "text_required"}));
    }
    let chat = match get_or_create_chat(state, id, &handle.brain()) {
        Ok(chat) => chat,
        Err(error) => return ApiResponse::json(400, json!({"error": error})),
    };
    if chat.generating.swap(true, Ordering::SeqCst) {
        return ApiResponse::json(409, json!({"error": "busy"}));
    }
    let result = drive_chat_turn(&handle, &chat, text);
    chat.generating.store(false, Ordering::SeqCst);
    result
}

fn get_or_create_chat(
    state: &UiState,
    id: &str,
    brain_id: &str,
) -> Result<Arc<SessionChat>, String> {
    let mut map = state.chats.lock().unwrap();
    if let Some(existing) = map.get(id) {
        return Ok(Arc::clone(existing));
    }
    let brain = (state.factory)(brain_id)?;
    let chat = Arc::new(SessionChat {
        live: Mutex::new(LiveBrain {
            brain,
            started: false,
            composer_opened: false,
        }),
        cancel: AtomicBool::new(false),
        generating: AtomicBool::new(false),
    });
    map.insert(id.to_string(), Arc::clone(&chat));
    Ok(chat)
}

fn drive_chat_turn(handle: &SessionHandle, chat: &SessionChat, text: &str) -> ApiResponse {
    if chat.cancel.load(Ordering::SeqCst) || handle.is_done() {
        return ApiResponse::json(409, json!({"error": "session_done"}));
    }
    let mut live = chat.live.lock().unwrap();
    if let Err(error) = ensure_session_brain(&mut live, &handle.brain()) {
        let _ = handle.push(SessionEvent::Error {
            message: error.clone(),
        });
        return ApiResponse::json(502, json!({"error": error}));
    }
    let baseline = match send_on_open_composer(&mut live, text) {
        Ok(baseline) => baseline,
        Err(error) => {
            let _ = handle.push(SessionEvent::Error {
                message: error.clone(),
            });
            return ApiResponse::json(502, json!({"error": error}));
        }
    };
    let wait_timeout =
        webagent_core::timeouts::resolve_timeout("wait_response", &handle.brain(), text, None);
    let mut ingest = StreamDeltaIngest::default();
    let mut on_update = |snapshot: &str| {
        if chat.cancel.load(Ordering::SeqCst) || handle.is_done() {
            return;
        }
        if let Some(delta) = ingest.push(snapshot) {
            let _ = handle.push(SessionEvent::TextDelta { text: delta });
        }
    };
    let response = match live
        .brain
        .wait_response_streaming(baseline, wait_timeout, &mut on_update)
    {
        Ok(response) => response,
        Err(error) => {
            if chat.cancel.load(Ordering::SeqCst) || handle.is_done() {
                let _ = live.brain.stop();
                return ApiResponse::json(
                    200,
                    serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
                );
            }
            let _ = handle.push(SessionEvent::Error {
                message: error.clone(),
            });
            return ApiResponse::json(502, json!({"error": error}));
        }
    };
    if chat.cancel.load(Ordering::SeqCst) || handle.is_done() {
        let _ = live.brain.stop();
        return ApiResponse::json(
            200,
            serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
        );
    }
    if response.backend_status == "rate_limit" || response.backend_status == "blocked" {
        let error = format!("{}: {}", response.backend_status, response.text.trim());
        let _ = handle.push(SessionEvent::Error {
            message: error.clone(),
        });
        return ApiResponse::json(502, json!({"error": error}));
    }
    if let Some(delta) = ingest.push(&response.text) {
        let _ = handle.push(SessionEvent::TextDelta { text: delta });
    }
    if handle.is_done() {
        return ApiResponse::json(
            200,
            serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
        );
    }
    let _ = handle.push(SessionEvent::TextComplete);
    ApiResponse::json(
        200,
        serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
    )
}

fn ensure_session_brain(live: &mut LiveBrain, brain_id: &str) -> Result<(), String> {
    if live.started {
        return Ok(());
    }
    // Offscreen by default (kein Mouseover-Hang). Reveal nur bei Login/Captcha
    // via BrainBackend::ensure_ready / show-API.
    live.brain.start(true)?;
    let ready_timeout =
        webagent_core::timeouts::resolve_timeout("ensure_ready", brain_id, "", None);
    let state = live
        .brain
        .ensure_ready(ready_timeout)
        .unwrap_or(SessionState::Error);
    if state != SessionState::Ready {
        let _ = live.brain.stop();
        live.started = false;
        return Err(format!("session_state={state:?}"));
    }
    live.started = true;
    Ok(())
}

fn send_on_open_composer(live: &mut LiveBrain, text: &str) -> Result<i32, String> {
    if !live.composer_opened {
        live.brain.new_chat()?;
        live.composer_opened = true;
    }
    match live.brain.send(text) {
        Ok(baseline) => Ok(baseline),
        Err(error) if live.composer_opened && composer_missing(&error) => {
            live.brain.new_chat()?;
            live.brain.send(text)
        }
        Err(error) => Err(error),
    }
}

fn stop(state: &UiState, id: &str) -> ApiResponse {
    let Some(handle) = state.sessions.get(id) else {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    };
    if handle.is_done() {
        return ApiResponse::json(409, json!({"error": "session_done"}));
    }
    let chat = {
        let mut map = state.chats.lock().unwrap();
        map.remove(id)
    };
    if let Some(chat) = chat {
        chat.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut live) = chat.live.try_lock() {
            let _ = live.brain.stop();
        }
    }
    if let Err(error) = handle.push(SessionEvent::Done {
        status: "cancelled".into(),
    }) {
        return ApiResponse::json(409, json!({"error": error}));
    }
    ApiResponse::json(
        200,
        serde_json::to_value(handle.snapshot()).unwrap_or(json!({})),
    )
}

fn events(state: &UiState, id: &str, query: &str) -> ApiResponse {
    let since = query
        .split('&')
        .find_map(|p| p.strip_prefix("since="))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    match state.sessions.events_since(id, since) {
        Some(Since::Exact { events }) => ApiResponse::json(
            200,
            json!({ "since": since, "gap": false, "events": events }),
        ),
        Some(Since::Gap { events }) => ApiResponse::json(
            200,
            json!({ "since": since, "gap": true, "events": events }),
        ),
        None => ApiResponse::json(404, json!({"error": "session_not_found"})),
    }
}

fn upload(state: &UiState, id: &str, body: &str) -> ApiResponse {
    if state.sessions.get(id).is_none() {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    }
    let parsed: UploadBody = serde_json::from_str(body).unwrap_or_default();
    if parsed.filename.trim().is_empty() {
        return ApiResponse::json(400, json!({"error": "filename_required"}));
    }
    // Kein Schreiben auf die Platte: T-202 nimmt den Upload nur an.
    ApiResponse::json(
        202,
        json!({
            "accepted": true,
            "filename": parsed.filename,
            "stored": false
        }),
    )
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|p| {
        p.strip_prefix(&format!("{key}="))
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
    })
}

fn list_sources(state: &UiState, query: &str) -> ApiResponse {
    let brain = query_param(query, "brain");
    let session_id = query_param(query, "session");
    if let Some(id) = session_id {
        let Some(handle) = state.sessions.get(&id) else {
            return ApiResponse::json(404, json!({"error": "session_not_found"}));
        };
        let brain = brain.unwrap_or_else(|| handle.brain());
        let cmd = QuelleCommand {
            brain: Some(brain.clone()),
            spec: QuelleSpec::List,
            save: false,
        };
        return match handle.apply_quelle(&cmd) {
            Ok(report) => {
                let active = handle.active_source();
                ApiResponse::json(
                    200,
                    json!({
                        "brain": brain,
                        "active": active,
                        "text": report.text,
                    }),
                )
            }
            Err(error) => ApiResponse::json(400, json!({"error": error})),
        };
    }
    let scope = webagent_api::source_scope::SourceScope::load_default();
    let listed = scope.list(brain.as_deref());
    ApiResponse::json(200, json!({ "sources": listed, "brain": brain }))
}

fn get_source(state: &UiState, id: &str) -> ApiResponse {
    let Some(handle) = state.sessions.get(id) else {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    };
    ApiResponse::json(
        200,
        serde_json::to_value(handle.active_source()).unwrap_or(json!({})),
    )
}

fn set_source(state: &UiState, id: &str, body: &str) -> ApiResponse {
    let Some(handle) = state.sessions.get(id) else {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    };
    let parsed: SourceBody = serde_json::from_str(body).unwrap_or_default();
    if parsed.source.trim().is_empty() {
        return ApiResponse::json(400, json!({"error": "source_required"}));
    }
    let brain = if parsed.brain.trim().is_empty() {
        handle.brain()
    } else {
        parsed.brain.trim().to_string()
    };
    let cmd = QuelleCommand {
        brain: Some(brain),
        spec: QuelleSpec::Set(parsed.source.trim().to_string()),
        save: parsed.save,
    };
    match handle.apply_quelle(&cmd) {
        Ok(report) => ApiResponse::json(
            200,
            json!({
                "persisted": report.persisted,
                "active": report.active,
                "text": report.text,
                "session": handle.snapshot(),
            }),
        ),
        Err(error) => ApiResponse::json(400, json!({"error": error})),
    }
}

fn list_groups(state: &UiState) -> ApiResponse {
    ApiResponse::json(200, json!({ "groups": state.groups.list() }))
}

fn slug_group_id(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        format!("g-{}", webagent_core::now_run_stamp())
    } else {
        slug
    }
}

fn create_group(state: &UiState, body: &str) -> ApiResponse {
    let parsed: NewGroup = serde_json::from_str(body).unwrap_or_default();
    let id = if parsed.id.trim().is_empty() {
        slug_group_id(&parsed.name)
    } else {
        parsed.id.trim().to_string()
    };
    match GroupSpec::new(id, parsed.name, parsed.brains) {
        Ok(spec) => match state.groups.insert(spec) {
            Ok(stored) => {
                ApiResponse::json(201, serde_json::to_value(&stored).unwrap_or(json!({})))
            }
            Err(error) => ApiResponse::json(409, json!({"error": error})),
        },
        Err(error) => ApiResponse::json(400, json!({"error": error})),
    }
}

fn route_group(method: &str, path: &str, body: &str, state: &UiState) -> Option<ApiResponse> {
    let rest = path.strip_prefix("/api/groups/")?;
    let (id, tail) = match rest.split_once('/') {
        Some((id, rest)) => (id, rest),
        None => (rest, ""),
    };
    if id.is_empty() {
        return None;
    }
    Some(match (method, tail) {
        ("GET", "") => get_group(state, id),
        ("POST", "run") => run_group_api(state, id, body),
        _ => ApiResponse::json(404, json!({"error": "not_found"})),
    })
}

fn get_group(state: &UiState, id: &str) -> ApiResponse {
    match state.groups.get(id) {
        Some(spec) => ApiResponse::json(200, serde_json::to_value(&spec).unwrap_or(json!({}))),
        None => ApiResponse::json(404, json!({"error": "group_not_found"})),
    }
}

fn run_group_api(state: &UiState, id: &str, body: &str) -> ApiResponse {
    let Some(spec) = state.groups.get(id) else {
        return ApiResponse::json(404, json!({"error": "group_not_found"}));
    };
    let parsed: GroupRunBody = serde_json::from_str(body).unwrap_or_default();
    if parsed.task.trim().is_empty() {
        return ApiResponse::json(400, json!({"error": "task_required"}));
    }
    let rounds = if parsed.rounds == 0 { 1 } else { parsed.rounds };
    let leader = if parsed.leader.trim().is_empty() {
        spec.brains[0].clone()
    } else {
        parsed.leader.trim().to_string()
    };
    match run_group(
        &state.sessions,
        &spec,
        parsed.task.trim(),
        rounds,
        &leader,
        stub_respond,
    ) {
        Ok(handle) => ApiResponse::json(
            201,
            json!({
                "group": spec,
                "session": handle.snapshot(),
                "run_id": handle.run_id(),
            }),
        ),
        Err(error) => ApiResponse::json(400, json!({"error": error})),
    }
}

fn post_quelle(state: &UiState, query: &str, body: &str) -> ApiResponse {
    let parsed: QuelleBody = serde_json::from_str(body).unwrap_or_default();
    let cmd = if !parsed.line.trim().is_empty() {
        let line = parsed.line.trim();
        let rest = line.strip_prefix("/quelle").unwrap_or(line).trim();
        match parse_quelle_args(rest) {
            Ok(cmd) => cmd,
            Err(error) => return ApiResponse::json(400, json!({"error": error})),
        }
    } else {
        let spec = parsed.spec.trim();
        let spec = if spec == "list" {
            QuelleSpec::List
        } else if spec.is_empty() {
            if parsed.brain.trim().is_empty() {
                QuelleSpec::List
            } else {
                QuelleSpec::Show
            }
        } else {
            QuelleSpec::Set(spec.to_string())
        };
        QuelleCommand {
            brain: if parsed.brain.trim().is_empty() {
                None
            } else {
                Some(parsed.brain.trim().to_string())
            },
            spec,
            save: parsed.save,
        }
    };
    let session_id = if parsed.session.trim().is_empty() {
        query_param(query, "session").unwrap_or_default()
    } else {
        parsed.session.trim().to_string()
    };
    if session_id.is_empty() {
        return ApiResponse::json(400, json!({"error": "session_required"}));
    }
    let Some(handle) = state.sessions.get(&session_id) else {
        return ApiResponse::json(404, json!({"error": "session_not_found"}));
    };
    match handle.apply_quelle(&cmd) {
        Ok(report) => ApiResponse::json(
            200,
            json!({
                "persisted": report.persisted,
                "active": report.active,
                "text": report.text,
                "session": handle.snapshot(),
            }),
        ),
        Err(error) => ApiResponse::json(400, json!({"error": error})),
    }
}
#[cfg(test)]
#[path = "../../../tests/webui/web_ui_api.rs"]
// Tests leben jetzt unter tests/webui/web_ui_api.rs (T-1089).
mod tests;
