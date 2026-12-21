use super::*;
use crate::fakebrain::{FakeBrain, Scenario};
use std::time::Duration;

fn test_ui(scenarios: Vec<Scenario>) -> UiState {
    UiState::with_chat_factory(move |_id| Ok(Box::new(FakeBrain::new("fake", scenarios.clone()))))
}

fn event_kind(event: &Value) -> &str {
    event
        .as_object()
        .and_then(|m| m.keys().next())
        .map(String::as_str)
        .unwrap_or("")
}

fn text_deltas(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter_map(|row| {
            row["event"]["TextDelta"]["text"]
                .as_str()
                .map(str::to_string)
        })
        .collect()
}

fn fetch_events(state: &UiState, id: &str) -> (Value, Vec<Value>) {
    let ev = dispatch(
        "GET",
        &format!("/api/sessions/{id}/events"),
        "since=0",
        "",
        state,
    );
    assert_eq!(ev.status, 200);
    let v: Value = serde_json::from_slice(&ev.body).unwrap();
    let events = v["events"].as_array().cloned().unwrap_or_default();
    (v, events)
}

fn post_session(state: &UiState) -> String {
    let resp = dispatch(
        "POST",
        "/api/sessions",
        "",
        r#"{"brain":"chatgpt","task":"hi"}"#,
        state,
    );
    assert_eq!(resp.status, 201);
    let v: Value = serde_json::from_slice(&resp.body).unwrap();
    v["run_id"].as_str().unwrap().to_string()
}

#[test]
fn health_braucht_keinen_browser() {
    let state = UiState::default();
    let resp = dispatch("GET", "/api/health/brains", "", "", &state);
    assert_eq!(resp.status, 200);
    let v: Value = serde_json::from_slice(&resp.body).unwrap();
    assert!(v.get("timestamp").is_some());
    assert!(v.get("brains").is_some());
}

#[test]
fn brains_show_hide_ohne_live_fenster_liefert_fehler() {
    let state = UiState::default();
    let show = dispatch("POST", "/api/brains/chatgpt/show", "", "", &state);
    assert!(
        show.status == 404 || show.status == 501,
        "status={}",
        show.status
    );
    let hide = dispatch("POST", "/api/brains/chatgpt/hide", "", "", &state);
    assert!(
        hide.status == 404 || hide.status == 501,
        "status={}",
        hide.status
    );
}

#[test]
fn capability_listet_brains() {
    let state = UiState::default();
    let resp = dispatch("GET", "/api/capability", "", "", &state);
    assert_eq!(resp.status, 200);
    let v: Value = serde_json::from_slice(&resp.body).unwrap();
    assert!(!v["brains"].as_array().unwrap().is_empty());
    let one = dispatch("GET", "/api/capability/chatgpt", "", "", &state);
    assert_eq!(one.status, 200);
    let one_v: Value = serde_json::from_slice(&one.body).unwrap();
    assert_eq!(one_v["brain_id"], "chatgpt");
}

#[test]
fn session_chat_stop_events() {
    let state = test_ui(vec![Scenario::Text("ok".into(), 0)]);
    let id = post_session(&state);
    let chat = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        r#"{"text":"hallo"}"#,
        &state,
    );
    assert_eq!(chat.status, 200);
    let ev = dispatch(
        "GET",
        &format!("/api/sessions/{id}/events"),
        "since=0",
        "",
        &state,
    );
    assert_eq!(ev.status, 200);
    let v: Value = serde_json::from_slice(&ev.body).unwrap();
    assert!(v["events"].as_array().unwrap().len() >= 2);
    let stop = dispatch("POST", &format!("/api/sessions/{id}/stop"), "", "", &state);
    assert_eq!(stop.status, 200);
    let again = dispatch("POST", &format!("/api/sessions/{id}/stop"), "", "", &state);
    assert_eq!(again.status, 409);
}

#[test]
fn upload_schreibt_nicht_und_braucht_session() {
    let state = UiState::default();
    let missing = dispatch(
        "POST",
        "/api/sessions/nope/upload",
        "",
        r#"{"filename":"a.txt"}"#,
        &state,
    );
    assert_eq!(missing.status, 404);
    let id = post_session(&state);
    let ok = dispatch(
        "POST",
        &format!("/api/sessions/{id}/upload"),
        "",
        r#"{"filename":"a.txt"}"#,
        &state,
    );
    assert_eq!(ok.status, 202);
    let v: Value = serde_json::from_slice(&ok.body).unwrap();
    assert_eq!(v["stored"], false);
}

#[test]
fn source_switch_ist_session_scope_ohne_auto_routing() {
    let state = UiState::default();
    let id = post_session(&state);
    let got = dispatch("GET", &format!("/api/sessions/{id}/source"), "", "", &state);
    assert_eq!(got.status, 200);
    let v: Value = serde_json::from_slice(&got.body).unwrap();
    assert_eq!(v["source"], "default");
    assert_eq!(v["kind"], "browser");

    let set = dispatch(
        "POST",
        &format!("/api/sessions/{id}/source"),
        "",
        r#"{"source":"openrouter","save":false}"#,
        &state,
    );
    assert_eq!(set.status, 200, "{}", String::from_utf8_lossy(&set.body));
    let set_v: Value = serde_json::from_slice(&set.body).unwrap();
    assert_eq!(set_v["persisted"], false);
    assert_eq!(set_v["active"]["source"], "openrouter");
    assert_eq!(set_v["session"]["source"], "openrouter");

    let other = dispatch(
        "POST",
        "/api/sessions",
        "",
        r#"{"brain":"chatgpt","task":"x"}"#,
        &state,
    );
    assert_eq!(other.status, 201);
    let other_v: Value = serde_json::from_slice(&other.body).unwrap();
    assert_eq!(other_v["source"], "default");

    let cmd = dispatch(
        "POST",
        "/api/quelle",
        "",
        &format!(r#"{{"session":"{id}","line":"/quelle claude default"}}"#),
        &state,
    );
    assert_eq!(cmd.status, 200);
    let cmd_v: Value = serde_json::from_slice(&cmd.body).unwrap();
    assert_eq!(cmd_v["persisted"], false);
    assert_eq!(cmd_v["active"]["source"], "default");
    assert_eq!(cmd_v["active"]["kind"], "browser");
}

#[test]
fn groups_create_list_and_run_share_session_stream() {
    let state = UiState::default();
    let bad = dispatch(
        "POST",
        "/api/groups",
        "",
        r#"{"name":"zu klein","brains":["A"]}"#,
        &state,
    );
    assert_eq!(bad.status, 400);

    let created = dispatch(
        "POST",
        "/api/groups",
        "",
        r#"{"id":"demo","name":"Demo 2er-Gruppe","brains":["A","B"]}"#,
        &state,
    );
    assert_eq!(
        created.status,
        201,
        "{}",
        String::from_utf8_lossy(&created.body)
    );
    let listed = dispatch("GET", "/api/groups", "", "", &state);
    assert_eq!(listed.status, 200);
    let listed_v: Value = serde_json::from_slice(&listed.body).unwrap();
    assert_eq!(listed_v["groups"].as_array().unwrap().len(), 1);

    let run = dispatch(
        "POST",
        "/api/groups/demo/run",
        "",
        r#"{"task":"2+2","rounds":1,"leader":"A"}"#,
        &state,
    );
    assert_eq!(run.status, 201, "{}", String::from_utf8_lossy(&run.body));
    let run_v: Value = serde_json::from_slice(&run.body).unwrap();
    let run_id = run_v["run_id"].as_str().unwrap();
    assert_eq!(run_v["session"]["brain"], "group:demo");
    assert_eq!(run_v["session"]["status"], "done");

    let ev = dispatch(
        "GET",
        &format!("/api/sessions/{run_id}/events"),
        "since=0",
        "",
        &state,
    );
    assert_eq!(ev.status, 200);
    let ev_v: Value = serde_json::from_slice(&ev.body).unwrap();
    assert_eq!(ev_v["gap"], false);
    let events = ev_v["events"].as_array().unwrap();
    assert!(events.len() >= 4);
    let last = events.last().unwrap();
    assert!(last["event"].get("Done").is_some() || last["event"]["status"] == "done");
}

#[test]
fn unique_suffix_strips_snapshots_and_chunks() {
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("Hel").as_deref(), Some("Hel"));
    assert_eq!(ingest.push("Hello").as_deref(), Some("lo"));
    assert_eq!(ingest.push("Hello"), None);
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("Hel").as_deref(), Some("Hel"));
    assert_eq!(ingest.push("lo").as_deref(), Some("lo"));
    assert_eq!(ingest.last_snapshot, "Hello");
    assert_eq!(ingest.push("Hel"), None);
}

#[test]
fn stream_ingest_drops_identical_consecutive_and_status() {
    let mut ingest = StreamDeltaIngest::default();
    // Wachsend
    assert_eq!(ingest.push("Hel").as_deref(), Some("Hel"));
    assert_eq!(ingest.push("Hello").as_deref(), Some("lo"));
    assert_eq!(ingest.push("Hello"), None);
    // Chunks
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("Hel").as_deref(), Some("Hel"));
    assert_eq!(ingest.push("lo").as_deref(), Some("lo"));
    assert_eq!(ingest.last_snapshot, "Hello");
    // Status → kein Delta
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("läuft\nTüfteln"), None);
    assert_eq!(ingest.push("PING").as_deref(), Some("PING"));
    assert_eq!(ingest.push("PING"), None);
    assert_eq!(ingest.push("PING"), None);
}

/// Live 0/3 proofs 2026-09-06: zai Thinking..., mistral UI clock, kimi CoT echo
/// must never become TextDelta; STREAM_OK after chrome must still emit.
#[test]
fn stream_ingest_drops_t501_live_chrome_snapshots() {
    let kimi_cot = concat!(
        "The user wants me to reply with exactly the token \"STREAM_OK\" ",
        "and nothing else. This is a very simple request. I should not add ",
        "any extra text, markdown formatting, or explanations. Just the exact token."
    );
    for chrome in ["Thinking...", "14:28", "3:58", kimi_cot] {
        let mut ingest = StreamDeltaIngest::default();
        assert_eq!(
            ingest.push(chrome),
            None,
            "chrome leaked as delta: {chrome:?}"
        );
    }
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("Thinking..."), None);
    assert_eq!(
        ingest.push("Thinking...\n\nSTREAM_OK").as_deref(),
        Some("STREAM_OK")
    );
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push("14:28"), None);
    assert_eq!(ingest.push("STREAM_OK").as_deref(), Some("STREAM_OK"));
    let mut ingest = StreamDeltaIngest::default();
    assert_eq!(ingest.push(kimi_cot), None);
    assert_eq!(
        ingest.push(&format!("{kimi_cot}\n\nSTREAM_OK")).as_deref(),
        Some("STREAM_OK")
    );
}

#[test]
fn chat_live_t501_chrome_then_stream_ok_emits_clean_token() {
    let kimi_cot = concat!(
        "The user wants me to reply with exactly the token \"STREAM_OK\" ",
        "and nothing else. This is a very simple request. I should not add ",
        "any extra text."
    );
    let state = test_ui(vec![Scenario::ReplaceSnapshots {
        polls: vec![
            "Thinking...".into(),
            "14:28".into(),
            kimi_cot.into(),
            format!("{kimi_cot}\n\nSTREAM_OK"),
        ],
        final_text: "STREAM_OK".into(),
    }]);
    let id = post_session(&state);
    let chat = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        r#"{"text":"reply with exactly STREAM_OK"}"#,
        &state,
    );
    assert_eq!(chat.status, 200, "{}", String::from_utf8_lossy(&chat.body));
    let (_, events) = fetch_events(&state, &id);
    let deltas = text_deltas(&events);
    for bad in ["Thinking", "14:28", "The user wants"] {
        assert!(
            !deltas.iter().any(|d| d.contains(bad)),
            "chrome/CoT as TextDelta ({bad}): {deltas:?}"
        );
    }
    assert_eq!(deltas.concat(), "STREAM_OK", "deltas={deltas:?}");
}

/// Live-Beweis T-301: TextDelta-Strings aus events_after.json als DOM-Snapshots.
/// Verbietet das seq-2–36 Muster (Status als Delta + identisches PING-Spam).
#[test]
fn chat_live_claude_replacement_snapshots_emit_single_ping() {
    let glyph = "\u{E02A}";
    let status = format!("läuft\n{glyph}\nVorbereiten einer einzelnen kurzen Antwort auf Deutsch");
    let thinking_ping = format!("Dachte 2 s nach\n{glyph}\nDachte 2 s nach\n\nPING");
    let mut polls = vec![
        "läuft\nTüfteln".into(),
        status.clone(),
        status.clone(),
        status,
        thinking_ping.clone(),
        thinking_ping,
    ];
    // seq 8–36: identisches PING
    for _ in 0..29 {
        polls.push("PING".into());
    }
    let state = test_ui(vec![Scenario::ReplaceSnapshots {
        polls,
        final_text: "PING".into(),
    }]);
    let id = post_session(&state);
    let chat = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        r#"{"text":"antworte nur mit PING"}"#,
        &state,
    );
    assert_eq!(chat.status, 200, "{}", String::from_utf8_lossy(&chat.body));
    let (_, events) = fetch_events(&state, &id);
    let deltas = text_deltas(&events);
    assert!(
        events
            .iter()
            .any(|e| event_kind(&e["event"]) == "TextComplete"
                || e["event"].as_str() == Some("TextComplete")),
        "TextComplete fehlt: {events:?}"
    );
    // Kein Status/Thinking als TextDelta
    for bad in ["läuft", "Tüfteln", "Vorbereiten", "Dachte"] {
        assert!(
            !deltas.iter().any(|d| d.contains(bad)),
            "Status/Thinking als TextDelta ({bad}): {deltas:?}"
        );
    }
    // Keine identischen aufeinanderfolgenden TextDeltas
    assert!(
        deltas.windows(2).all(|w| w[0] != w[1]),
        "identische consecutive TextDeltas: {deltas:?}"
    );
    // Genau ein Chat-Delta PING, oder Deltas die eindeutig zu PING joinen
    let joined = deltas.concat();
    assert_eq!(joined, "PING", "deltas={deltas:?}");
    assert_eq!(deltas.iter().filter(|d| d.as_str() == "PING").count(), 1);
}

#[test]
fn chat_multi_turn_unique_deltas_ohne_echo_und_ohne_done() {
    let state = test_ui(vec![
        Scenario::Stream(vec!["Hel".into(), "lo".into()]),
        Scenario::Stream(vec!["Wor".into(), "ld".into()]),
    ]);
    let id = post_session(&state);
    let prompt = "hallo welt, bitte nicht echo";
    let first = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        &format!(r#"{{"text":"{prompt}"}}"#),
        &state,
    );
    assert_eq!(
        first.status,
        200,
        "{}",
        String::from_utf8_lossy(&first.body)
    );
    let second = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        r#"{"text":"noch eine frage"}"#,
        &state,
    );
    assert_eq!(
        second.status,
        200,
        "{}",
        String::from_utf8_lossy(&second.body)
    );
    let (body, events) = fetch_events(&state, &id);
    assert_eq!(body["gap"], false);
    let seqs: Vec<u64> = events.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "seqs={seqs:?}");
    let deltas = text_deltas(&events);
    assert_eq!(deltas, vec!["Hel", "lo", "Wor", "ld"]);
    assert_ne!(deltas.first().map(String::as_str), Some(prompt));
    assert!(!deltas.iter().any(|d| d == prompt));
    assert!(!deltas.iter().any(|d| d == "Hello" || d == "World"));
    assert!(!events.iter().any(|e| event_kind(&e["event"]) == "Done"));
    let snap: Value = serde_json::from_slice(&second.body).unwrap();
    assert_eq!(snap["done"], false);
}

#[test]
fn chat_stop_reconnect_mid_turn() {
    let template = {
        let mut brain = FakeBrain::new(
            "fake",
            vec![Scenario::Stream(vec![
                "aa".into(),
                "bb".into(),
                "cc".into(),
            ])],
        );
        brain.chunk_delay = Duration::from_millis(50);
        brain
    };
    let state = UiState::with_chat_factory(move |_id| Ok(Box::new(template.clone())));
    let id = post_session(&state);
    let state_thread = state.clone();
    let id_thread = id.clone();
    let worker = std::thread::spawn(move || {
        dispatch(
            "POST",
            &format!("/api/sessions/{id_thread}/chat"),
            "",
            r#"{"text":"langsam"}"#,
            &state_thread,
        )
    });
    let mut mid = None;
    for _ in 0..40 {
        let (body, events) = fetch_events(&state, &id);
        if !text_deltas(&events).is_empty() {
            assert_eq!(body["gap"], false);
            mid = Some(events);
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mid = mid.expect("reconnect muss Deltas mitten im Turn sehen");
    assert!(
        !mid.iter().any(|e| event_kind(&e["event"]) == "Done"),
        "kein Done vor Stop"
    );
    let stop = dispatch("POST", &format!("/api/sessions/{id}/stop"), "", "", &state);
    assert_eq!(stop.status, 200);
    let chat_resp = worker.join().expect("chat-thread");
    assert_eq!(chat_resp.status, 200);
    let again_chat = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        r#"{"text":"zu spaet"}"#,
        &state,
    );
    assert_eq!(again_chat.status, 409);
    let (_, events) = fetch_events(&state, &id);
    let last = events.last().expect("events");
    assert_eq!(last["event"]["Done"]["status"], "cancelled");
    let deltas = text_deltas(&events);
    assert!(!deltas.iter().any(|d| d == "langsam"));
}

#[test]
fn chat_echo_ist_kein_assistenten_delta() {
    let state = test_ui(vec![Scenario::Text("antwort".into(), 0)]);
    let id = post_session(&state);
    let prompt = "genau dieser prompt darf nicht als delta erscheinen";
    let chat = dispatch(
        "POST",
        &format!("/api/sessions/{id}/chat"),
        "",
        &format!(r#"{{"text":"{prompt}"}}"#),
        &state,
    );
    assert_eq!(chat.status, 200);
    let (_, events) = fetch_events(&state, &id);
    let deltas = text_deltas(&events);
    assert!(!deltas.is_empty());
    assert_ne!(deltas[0], prompt);
    assert!(!deltas.iter().any(|d| d == prompt));
    assert_eq!(deltas.concat(), "antwort");
}
