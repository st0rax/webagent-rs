//! brain — BrainBackend-Trait und zugehörige Typen (portiert aus base.py).

use crate::inference_types::{BrowserAttachment, WebSearchObservation};

/// Session-Status eines Brain-Backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Ready,
    /// Eine Anmelde-Wand wurde GESEHEN (sichtbarer Anmelden-Knopf). Ein Beleg.
    LoginRequired,
    Cloudflare,
    /// Weder Anmelde-Wand noch Anmelde-Nachweis gefunden.
    ///
    /// Bewusst von [`SessionState::LoginRequired`] getrennt: „ich habe eine
    /// Anmelde-Wand gesehen" und „ich habe meinen Indikator nicht gefunden"
    /// sind verschiedene Aussagen mit sehr verschiedener Sicherheit. Der
    /// zweite Fall entsteht auch bei einem Website-Umbau oder einer Seite, die
    /// noch nicht fertig geladen ist.
    ///
    /// Am 07.08.2026 landeten beide im selben Topf: alle acht Brains wurden mit
    /// „Login noetig" fuer sechs Stunden gesperrt, obwohl jedes einzelne
    /// angemeldet war — beim anschliessenden Login musste Storax kein einziges
    /// Mal Zugangsdaten eingeben.
    Unbestimmt,
    Error,
}

impl SessionState {
    /// Autoritaere Barriere: hier bringt ein Prompt-Versuch nichts, weil die
    /// WebView-Verbindung tot ist (`Error`) oder die Seite aktiv blockiert
    /// (`Cloudflare`). Nur diese Zustaende duerfen den Prompt verhindern.
    pub fn is_hard_block(self) -> bool {
        matches!(self, SessionState::Error | SessionState::Cloudflare)
    }

    /// Weicher Login-Zweifel: kein Beleg fuer „bereit", aber auch kein Beleg
    /// fuer eine echte Anmelde-Wand. Beides kann ein FALSE POSITIVE sein —
    /// `Unbestimmt` vor allem bei Selektor-Drift, `LoginRequired` bei einem
    /// veralteten Login-Knopf-Selektor. Die echte Antwort entscheidet: kommt
    /// sie zurueck, war die Vorabpruefung falsch.
    ///
    /// History: am 07.08.2026 sperrte genau diese Vermischung alle acht Brains
    /// fuer sechs Stunden, obwohl alle angemeldet waren (siehe `Unbestimmt`).
    pub fn is_soft_login_doubt(self) -> bool {
        matches!(self, SessionState::Unbestimmt | SessionState::LoginRequired)
    }
}

/// Antwort vom Brain-Backend nach einer Nachricht.
#[derive(Debug, Clone)]
pub struct BrainResponse {
    pub text: String,
    pub message_index: i32,
    pub generation_complete: bool,
    pub backend_status: String,
    pub raw_html: String,
    pub first_text_ms: Option<u64>,
    pub stop_first_seen_ms: Option<u64>,
    pub stop_gone_ms: Option<u64>,
    pub completion_ms: Option<u64>,
    pub completion_reason: Option<String>,
    pub polls: Option<u32>,
}

impl Default for BrainResponse {
    fn default() -> Self {
        Self {
            text: String::new(),
            message_index: -1,
            generation_complete: true,
            backend_status: "ok".to_string(),
            raw_html: String::new(),
            first_text_ms: None,
            stop_first_seen_ms: None,
            stop_gone_ms: None,
            completion_ms: None,
            completion_reason: None,
            polls: None,
        }
    }
}

/// Trait für Brain-Backends (Browser-basierte LLM-Interfaces).
pub trait BrainBackend {
    /// Eindeutige ID des Backends (z.B. "chatgpt", "claude").
    fn brain_id(&self) -> &str;

    /// Startet das Backend (Browser-Session).
    fn start(&mut self, headless: bool) -> Result<(), String>;

    /// Stoppt das Backend und schließt den Browser.
    fn stop(&mut self) -> Result<(), String>;

    /// Holt ein offscreen-WebView onscreen (Login/Captcha). Default: no-op.
    fn reveal_onscreen(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Parkt ein onscreen-WebView wieder offscreen. Default: no-op.
    fn park_offscreen(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Wartet bis das Backend bereit ist (Login, Cloudflare, etc.).
    fn ensure_ready(&mut self, timeout: f64) -> Result<SessionState, String>;

    /// Gibt den aktuellen Session-Status zurück.
    fn session_state(&self) -> SessionState;

    /// Startet einen neuen Chat.
    fn new_chat(&mut self) -> Result<(), String>;

    /// Sendet eine Nachricht. Gibt assistant_count_before zurück.
    fn send(&mut self, text: &str) -> Result<i32, String>;

    /// Wartet auf die Antwort des Assistenten.
    fn wait_response(&mut self, baseline_count: i32, timeout: f64)
        -> Result<BrainResponse, String>;

    /// Wie `wait_response`, meldet aber wachsende Antwort-Snapshots bereits
    /// waehrend der Generierung. Backends ohne inkrementelle Beobachtung
    /// liefern mindestens den finalen Snapshot.
    fn wait_response_streaming(
        &mut self,
        baseline_count: i32,
        timeout: f64,
        on_update: &mut dyn FnMut(&str),
    ) -> Result<BrainResponse, String> {
        let response = self.wait_response(baseline_count, timeout)?;
        if !response.text.is_empty() {
            on_update(&response.text);
        }
        Ok(response)
    }

    /// Prüft, ob der Benutzer eingeloggt ist.
    fn is_logged_in(&self) -> bool;

    /// Klickt auf den Login-Button (falls vorhanden).
    fn click_login(&mut self) -> Result<(), String>;

    /// Wartet darauf, dass der Benutzer sich einloggt.
    fn wait_for_login(&mut self, poll_interval: f64) -> Result<(), String>;

    /// Gibt eine Backend-neutrale Conversation-Referenz zurück (z.B. URL).
    fn get_conversation_ref(&self) -> Option<String>;

    /// Stellt eine gespeicherte Conversation wieder her.
    fn restore_conversation(&mut self, reference: &str) -> Result<bool, String>;

    /// Stellt eine gespeicherte Conversation wieder her und laedt die Seite
    /// dabei **wirklich** neu.
    ///
    /// Der Standard laedt genauso wie [`BrainBackend::restore_conversation`];
    /// das Browser-Backend ueberschreibt die Methode, weil eine blosse
    /// Navigation von der SPA uebergangen werden kann, wenn die Origin schon
    /// offen ist. Dann laedt die Konversation nicht nach und eine Nachricht
    /// landet in einem neuen Chat.
    fn restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
        self.restore_conversation(reference)
    }

    /// Gibt Zugriff auf die Playwright-Page für Diagnose (optional).
    fn page(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// Schaltet einen erkennbaren UI-Umschalter aus. Backends ohne Oberflaeche
    /// melden `false`; das Browser-Backend ueberschreibt die Methode (T-1006).
    fn disable_toggle(&self, _key: &str) -> bool {
        false
    }

    /// Diagnostic snapshot for a failed turn. Plain backends report only the
    /// session state; the browser backend adds its measured DOM inventory.
    fn diagnostic_state(&self) -> String {
        format!("session_state={:?}", self.session_state())
    }
}

/// Marker in einer Fehlermeldung: der Renderer hat nicht geantwortet (D-2).
///
/// Ein eingefrorener WebView2-Renderer laesst jede harte Navigation das volle
/// Navigationsbudget (30 s) verbrauchen und beendet den Turn. Mit diesem
/// Marker erkennt der Relay-Pfad den Stall, startet den Browser mit einer
/// frischen Runtime neu und meldet die Ursache statt eines generischen
/// Navigationstimeouts.
pub const RENDERER_STALL_MARKER: &str = "renderer_unresponsive";

/// Ist die Fehlermeldung ein Renderer-Stall (D-2)?
///
/// **Eng, nicht lose:** der Marker muss am Anfang eines Fehlersegments stehen
/// und dort von einem Doppelpunkt gefolgt werden. Die Fehlermeldungen der
/// Produzenten sehen so aus:
///
/// ```text
/// renderer_unresponsive: start: WebView antwortete nicht auf den Liveness-Ping
/// ```
///
/// Ein blosser Teilstring-Abgleich (`error.contains("renderer_unresponsive")`)
/// wuerde auch einen Provider-Text treffen, der das Wort zufaellig erwaehnt,
/// und damit einen doppelten Attach ausloesen. Segment-Anfang + Doppelpunkt
/// faengt dagegen nur die Marker-Erzeuger — auch dann, wenn eine aeussere
/// Schicht den Fehler einpackt (`auto_attach_timeout: ... (renderer_unresponsive: ...)`).
pub fn is_renderer_stall(error: &str) -> bool {
    let marker = format!("{RENDERER_STALL_MARKER}:");
    error
        .split(['(', ')', '[', ']', '\n'])
        .any(|segment| segment.trim_start().starts_with(&marker))
}

/// Core-facing relay turn loop. The concrete browser implementation lives in
/// the transport layer; relay itself only knows this trait (T-1006).
pub trait RelayBackend {
    /// Starts the underlying session. Defaults keep turn-loop mocks simple;
    /// the browser implementation delegates to `WebBrainBackend::start`.
    fn relay_start(&mut self, _headless: bool) -> Result<(), String> {
        Ok(())
    }
    fn relay_ensure_ready(&mut self, _timeout: f64) -> Result<SessionState, String> {
        Ok(SessionState::Ready)
    }
    fn relay_switch_model(&mut self, _want: &str) -> Result<String, String> {
        Ok(String::new())
    }
    fn relay_new_chat(&mut self) -> Result<(), String>;
    /// T-1019: Ist der anhaengende Browser-Tab auf einer Konversationsseite
    /// (z. B. `/c/<id>`), traegt er eine laufende Provider-Konversation. Nur
    /// dann darf der Turn ohne `relay_new_chat()` fortgesetzt werden.
    /// Backends ohne Browser melden false und behalten die alte Semantik.
    fn relay_conversation_active(&self) -> bool {
        false
    }
    /// Aktuelle Provider-Thread-URL, falls der Browser auf einer Konversation sitzt.
    fn relay_conversation_ref(&self) -> Option<String> {
        None
    }
    /// Provider-Thread wiederherstellen (Launcher-Agent-Kontext). Default: no-op.
    fn relay_restore_conversation(&mut self, _reference: &str) -> Result<bool, String> {
        Ok(false)
    }
    /// Provider-Thread wiederherstellen und dabei die Seite **wirklich** neu
    /// laden.
    ///
    /// Der Browser-Tab kann bereits auf derselben Origin stehen (z. B. auf der
    /// Landingpage). Dann genuegt eine blosse Navigation nicht: die SPA laedt
    /// die Konversation nicht nach, und eine Nachricht landet in einem neuen
    /// Chat. Der strikte Resume-Pfad nutzt diese Variante; der Default
    /// delegiert, damit bestehende Backends unveraendert bleiben.
    fn relay_restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
        self.relay_restore_conversation(reference)
    }
    fn relay_send_with_attachments(
        &mut self,
        text: &str,
        attachments: &[BrowserAttachment],
    ) -> Result<i32, String>;
    fn relay_wait_response_streaming(
        &mut self,
        baseline_count: i32,
        timeout: f64,
        on_update: &mut dyn FnMut(&str),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<BrainResponse, String>;
    fn relay_stop(&mut self) -> Result<(), String>;
    /// API turns need a visible renderer. Backends without a window no-op.
    fn relay_reveal_for_turn(&mut self) -> Result<(), String> {
        Ok(())
    }
    /// T-950: web-search state after `new_chat` and before sending. A backend
    /// without a page has nothing to observe and returns `None`.
    fn relay_web_search_state(&mut self) -> Option<WebSearchObservation> {
        None
    }
}

/// Core-facing image-generation turn backend (T-1009).
///
/// Image generators often finish an artifact without ever producing an
/// assistant text message, so the relay image path needs its own small
/// lifecycle rather than the text [`RelayBackend`]. The concrete browser
/// implementation lives in the transport layer; callers only see this trait.
pub trait ImageGenerationBackend {
    fn image_start(&mut self, headless: bool) -> Result<(), String>;
    fn image_ensure_ready(&mut self, timeout: f64) -> Result<SessionState, String>;
    fn image_new_chat(&mut self) -> Result<(), String>;
    fn image_enable_generation_mode(&mut self) -> Result<(), String>;
    /// Marks the current UI state so previews from enabling the tool are not
    /// mistaken for a generated artifact.
    fn image_mark_baseline(&mut self) -> Result<(), String>;
    fn image_send(&mut self, prompt: &str) -> Result<(), String>;
    fn image_wake_renderer(&mut self);
    fn image_latest(&self) -> Result<Option<(String, String)>, String>;
    fn image_provider_error(&self) -> Option<String>;
    fn image_report(&self) -> String;
    fn image_stop(&mut self) -> Result<(), String>;
}

/// Read-only page probe that core may ask of a transport backend.
///
/// This is the small capability behind later panel/window work; it never
/// exposes a WebView type. Implementors decide how much of a page snapshot is
/// safe to hand out.
pub trait PageProbe {
    /// Stable label used in diagnostics (usually the brain id).
    fn page_label(&self) -> &str;
    /// Whether a page is currently attached.
    fn has_page(&self) -> bool {
        false
    }
    /// Bounded text snapshot of the page, when one can be read.
    fn page_snapshot(&self, _max_chars: usize) -> Option<String> {
        None
    }
}

/// Factory boundary between core/api callers and the concrete browser backend.
///
/// The marker type is deliberately in core so callers need no transport path.
/// The implementation is supplied by the browser module at link time.
pub trait BackendFactory {
    /// Plain backend for benchmark/counting turns.
    fn create_brain_backend(brain_id: &str) -> Result<Box<dyn BrainBackend>, String>;
    /// Backend with the relay-specific turn operations.
    fn create_relay_backend(brain_id: &str) -> Result<Box<dyn RelayBackend>, String>;
    /// Backend for image-generation turns (T-1009).
    fn create_image_backend(brain_id: &str) -> Result<Box<dyn ImageGenerationBackend>, String>;
}

/// `true`, wenn eine Brain-Antwort inhaltsleer ist und ein erneuter Versuch
/// sinnvoll erscheint — leer, nur Whitespace, oder die Ausfallmeldung mancher
/// Oberflächen. (Von gemini im Benchmark gebaut, Ernte 2026-07-21.)
pub fn is_retryable_empty_response(response: &str) -> bool {
    let trimmed = response.trim();
    if trimmed.is_empty() {
        return true;
    }

    // Protokoll-Nutzlast hat Vorrang vor Banner-Phrasen. Dateiinhalt und
    // Aufgaben koennen legitimerweise Texte wie `usage limit` enthalten. Im
    // Run 20260813_182931 enthielt eine vollstaendige EDIT-Action genau solchen
    // Code und wurde vor dem Parser als `brain_unavailable` verworfen. Eine
    // begonnene Tool-Antwort muss stattdessen normal geparst bzw. repariert
    // werden; echte Provider-Banner enthalten keine WEBAGENT/1-Nutzlast.
    if crate::protocol::has_protocol_payload(trimmed) {
        return false;
    }
    let low = trimmed.to_lowercase();

    // Anbieter-Block: eine EINZIGE solche Phrase genuegt. „You have reached the
    // daily usage limit" steht nie in einer echten Antwort — qwen lieferte am
    // 2026-07-21 daneben noch „Oops! There was an issue connecting to …", also
    // matchte nicht JEDE Zeile, und die Alles-oder-nichts-Pruefung liess den
    // Block durch. Sechs Wiederholungen gegen ein Brain, das fuer 2h weg war.
    if PROVIDER_BLOCK_PHRASES.iter().any(|p| low.contains(p)) {
        return true;
    }

    // UI-Glitch: hier ist die Alles-oder-nichts-Pruefung bewusst streng. Eine
    // Glitch-Phrase KANN neben echtem Inhalt stehen (zai: „No response …" plus
    // ein SyntaxError — beide Glitch; aber „No response …" plus ein echtes
    // WEBAGENT/1 EDIT ist Inhalt und darf nicht verworfen werden).
    trimmed
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(is_ui_glitch_line)
}

/// `true`, wenn die GANZE Antwort nur eine Begruessung bzw. ein
/// Identitaets-Stub ist und kein Auftrag bearbeitet wurde. Beobachtet in der
/// OpenCode-Session `Greeting` am 2026-11-26: `chatgpt`, `Hallo.` und
/// `chatgpt bereit.` als Endantwort auf Auftraege mit aktiven Client-Tools.
///
/// Bewusst eng: Protokoll-Nutzlast hat Vorrang, und mehrsaetzige Antworten
/// (z. B. „chatgpt bereit. Was steht an?") fallen nicht hierunter. Ob ein
/// solcher Stub ein Fehler ist, entscheidet der Aufrufer anhand des
/// Tool-Kontexts — eine echte Begruessung ohne Tools bleibt unberuehrt.
pub fn is_greeting_only_response(response: &str) -> bool {
    let trimmed = response.trim();
    if trimmed.is_empty() || crate::protocol::has_protocol_payload(trimmed) {
        return false;
    }
    let normalized = trimmed
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '!' | '?'))
        .to_lowercase();
    matches!(
        normalized.as_str(),
        "chatgpt"
            | "chatgpt bereit"
            | "chatgpt ist bereit"
            | "bereit"
            | "hallo"
            | "hi"
            | "hola"
            | "hello"
            | "hey"
    )
}

/// Phrasen, die eine Anbieter-Blockade signalisieren (Kontingent erschöpft,
/// Dienst überlastet). Spiegelt `browser::BLOCK_PHRASES` (dort für den
/// Seiten-Scan) — Änderungen hier und dort zusammen pflegen. Bewusst mehrwortig,
/// damit ein Fachvorschlag über „Rate-Limiting" nicht anschlägt.
const PROVIDER_BLOCK_PHRASES: &[&str] = &[
    "usage limit",
    "nutzungslimit",
    "daily limit",
    "message limit",
    "limit reached",
    "limit erreicht",
    "too many requests",
    "quota exceeded",
    "you have reached",
    "issue connecting",
    // ChatGPT-Weboberfläche bei temporärer Provider-Auslastung. Der zweite
    // Buttontext („Erneut versuchen") ist kein Modellinhalt und darf den
    // externen Block nicht zu einem Protokollfehler umdeuten.
    "if this issue persists please contact us through our help center",
];

/// `true`, wenn eine Zeile ein reiner UI-Glitch ist (leere/kaputte Antwort der
/// Oberfläche, kein Inhalt des Modells).
fn is_ui_glitch_line(line: &str) -> bool {
    let low = line.trim().to_lowercase();
    const UI_GLITCHES: &[&str] = &[
        "no response",
        "please try again",
        "try again later",
        "is not valid json",
        "unexpected token",
        "<!doctype",
        "something went wrong",
        "an error occurred",
        "network error",
        "failed to fetch",
    ];
    UI_GLITCHES.iter().any(|p| low.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyProbe;

    impl PageProbe for DummyProbe {
        fn page_label(&self) -> &str {
            "dummy"
        }
        fn has_page(&self) -> bool {
            true
        }
        fn page_snapshot(&self, max_chars: usize) -> Option<String> {
            Some("sehr langer Seiteninhalt".chars().take(max_chars).collect())
        }
    }

    #[test]
    fn page_probe_exposes_a_bounded_snapshot() {
        let probe = DummyProbe;
        assert_eq!(probe.page_label(), "dummy");
        assert!(probe.has_page());
        assert_eq!(
            probe.page_snapshot(4).as_deref(),
            Some("sehr"),
            "snapshot must respect the caller's bound"
        );
    }

    #[test]
    fn test_is_retryable_empty_response() {
        assert!(is_retryable_empty_response(""));
        assert!(is_retryable_empty_response("   \n\t  "));
        assert!(is_retryable_empty_response(
            "No response, Please try again later."
        ));
        assert!(!is_retryable_empty_response(
            "Die Aufgabe wurde abgeschlossen."
        ));
        // Eine Zeile, die NUR aus einer UI-Fehlermeldung besteht, ist jetzt
        // ebenfalls "kein Inhalt" — geminis Originalfassung verneinte das,
        // konnte damit aber den realen zai-Fall nicht fangen.
        assert!(is_retryable_empty_response("SyntaxError: Unexpected token"));
    }

    #[test]
    fn test_is_greeting_only_response() {
        for stub in [
            "chatgpt",
            " ChatGPT ",
            "hallo.",
            " Hi! ",
            "HOLA?",
            "chatgpt bereit.",
            "ChatGPT ist bereit",
            "bereit",
        ] {
            assert!(
                is_greeting_only_response(stub),
                "Stub nicht erkannt: {stub:?}"
            );
        }
        for real in [
            "chatgpt bereit. Was steht an?",
            "Hallo, wie kann ich helfen?",
            "Die Datei wurde angelegt.",
            "",
        ] {
            assert!(
                !is_greeting_only_response(real),
                "echte Antwort faelschlich als Stub: {real:?}"
            );
        }
        assert!(!is_greeting_only_response(
            "WEBAGENT_INFERENCE/1\n{\"tool_calls\":[]}"
        ));
    }

    /// Dummy-Backend für Kompilier-Tests.
    struct DummyBrain {
        id: String,
        state: SessionState,
    }

    impl DummyBrain {
        fn new(id: &str) -> Self {
            Self {
                id: id.to_string(),
                state: SessionState::Ready,
            }
        }
    }

    impl BrainBackend for DummyBrain {
        fn brain_id(&self) -> &str {
            &self.id
        }

        fn start(&mut self, _headless: bool) -> Result<(), String> {
            self.state = SessionState::Ready;
            Ok(())
        }

        fn stop(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn ensure_ready(&mut self, _timeout: f64) -> Result<SessionState, String> {
            Ok(self.state)
        }

        fn session_state(&self) -> SessionState {
            self.state
        }

        fn new_chat(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn send(&mut self, _text: &str) -> Result<i32, String> {
            Ok(0)
        }

        fn wait_response(
            &mut self,
            _baseline_count: i32,
            _timeout: f64,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "Dummy response".to_string(),
                ..Default::default()
            })
        }

        fn is_logged_in(&self) -> bool {
            true
        }

        fn click_login(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn wait_for_login(&mut self, _poll_interval: f64) -> Result<(), String> {
            Ok(())
        }

        fn get_conversation_ref(&self) -> Option<String> {
            Some("dummy://conversation/123".to_string())
        }

        fn restore_conversation(&mut self, _reference: &str) -> Result<bool, String> {
            Ok(true)
        }
    }

    #[test]
    fn test_dummy_brain_compiles() {
        let mut brain = DummyBrain::new("test");
        assert_eq!(brain.brain_id(), "test");
        assert_eq!(brain.session_state(), SessionState::Ready);

        brain.start(true).unwrap();
        assert_eq!(brain.ensure_ready(10.0).unwrap(), SessionState::Ready);

        brain.new_chat().unwrap();
        let count = brain.send("Hello").unwrap();
        let response = brain.wait_response(count, 30.0).unwrap();
        assert_eq!(response.text, "Dummy response");

        assert!(brain.is_logged_in());
        assert_eq!(
            brain.get_conversation_ref(),
            Some("dummy://conversation/123".to_string())
        );

        brain.stop().unwrap();
    }

    #[test]
    fn test_session_state_enum() {
        assert_eq!(SessionState::Ready, SessionState::Ready);
        assert_ne!(SessionState::Ready, SessionState::LoginRequired);
    }

    /// D-2: der Stall-Marker erkennt genau die Renderer-Stalls. Ein
    /// Navigationstimeout **ohne** Marker darf nicht als Stall gelten — sonst
    /// wuerde der Relay-Pfad einen Login-Fehler oder ein Cloudflare-Problem
    /// mit einer frischen Runtime wiederholen.
    #[test]
    fn renderer_stall_marker_erkennt_nur_den_stall() {
        assert!(is_renderer_stall(&format!(
            "{RENDERER_STALL_MARKER}: start: WebView antwortete nicht"
        )));
        // Eingepackt von einer aeusseren Schicht: der Marker sitzt in einem
        // Klammer-Segment und muss trotzdem erkannt werden.
        assert!(is_renderer_stall(
            "auto_attach_timeout: routed=chatgpt after 33s (renderer_unresponsive: start: WebView antwortete nicht)"
        ));
        assert!(!is_renderer_stall(
            "Navigation timeout after 32.01s to https://chatgpt.com/ (limit 30s): page-timeout"
        ));
        assert!(!is_renderer_stall("Login erforderlich"));
        assert!(!is_renderer_stall(""));
    }

    /// D-2 (Runde 2): der Marker darf **nicht** an einem beliebigen Provider-Text
    /// haengen. Ein Fehler, der das Wort nur erwaehnt, ist kein Stall — sonst
    /// wuerde der Relay-Pfad einen doppelten Attach ausloesen.
    #[test]
    fn renderer_stall_marker_igniert_zufaellige_woerter() {
        assert!(!is_renderer_stall(
            "provider error: the page mentioned renderer_unresponsive in its body"
        ));
        assert!(!is_renderer_stall(
            "navigation failed: https://example.com/renderer_unresponsive"
        ));
        // Der Marker als **eigenes** Segment (Anfang) bleibt ein Stall.
        assert!(is_renderer_stall(
            "(renderer_unresponsive: start: WebView antwortete nicht)"
        ));
    }

    #[test]
    fn nur_echte_barrieren_sind_harte_blocks() {
        assert!(SessionState::Error.is_hard_block());
        assert!(SessionState::Cloudflare.is_hard_block());
        assert!(!SessionState::Ready.is_hard_block());
        assert!(!SessionState::Unbestimmt.is_hard_block());
        assert!(!SessionState::LoginRequired.is_hard_block());
    }

    #[test]
    fn login_zweifel_ist_weich_und_nicht_ready() {
        assert!(SessionState::Unbestimmt.is_soft_login_doubt());
        assert!(SessionState::LoginRequired.is_soft_login_doubt());
        assert!(!SessionState::Ready.is_soft_login_doubt());
        assert!(!SessionState::Error.is_soft_login_doubt());
        assert!(!SessionState::Cloudflare.is_soft_login_doubt());
        // Kein Zustand ist gleichzeitig harte Barriere und weicher Zweifel.
        for state in [
            SessionState::Ready,
            SessionState::LoginRequired,
            SessionState::Cloudflare,
            SessionState::Unbestimmt,
            SessionState::Error,
        ] {
            assert!(!(state.is_hard_block() && state.is_soft_login_doubt()));
        }
    }

    #[test]
    fn test_brain_response_default() {
        let response = BrainResponse::default();
        assert_eq!(response.text, "");
        assert_eq!(response.message_index, -1);
        assert!(response.generation_complete);
        assert_eq!(response.backend_status, "ok");
        assert_eq!(response.raw_html, "");
    }

    #[test]
    fn real_zai_ui_failure_is_recognised_as_retryable() {
        // Wortlaut aus dem Lauf 20260721_173223 (zai, status brain_incomplete):
        // zwei Zeilen, deshalb lief der reine Gleichheitsvergleich ins Leere.
        let raw = "No response, Please try again later.
                   SyntaxError: Unexpected token '<', \"<!doctypeh\"... is not valid JSON";
        assert!(is_retryable_empty_response(raw));
    }

    #[test]
    fn a_real_answer_is_never_treated_as_a_ui_failure() {
        assert!(!is_retryable_empty_response(
            "{\"protocol\":\"webagent/1\",\"actions\":[{\"id\":\"a\",\"type\":\"message\",\"text\":\"fertig\"}]}"
        ));
        assert!(!is_retryable_empty_response(
            "Die Aufgabe wurde abgeschlossen."
        ));
    }

    #[test]
    fn a_mixed_answer_counts_as_content() {
        // Enthaelt die Antwort NEBEN der Fehlermeldung echten Inhalt, ist sie
        // kein Ausfall — sonst verwirft der Filter brauchbare Arbeit.
        let mixed = "No response, Please try again later.
                     WEBAGENT/1 EDIT
                     path: src/brain.rs";
        assert!(!is_retryable_empty_response(mixed));
    }

    #[test]
    fn qwens_daily_limit_is_recognised_as_unavailable() {
        // Wortlaut aus Lauf 20260721_225309: qwen antwortete sechsmal so, der
        // Controller wiederholte jedes Mal, und der Fehlschlag zaehlte gegen
        // qwen — obwohl es schlicht fuer 2 Stunden gesperrt war.
        let raw = "Oops! There was an issue connecting to Qwen3.7-Plus.
                   You have reached the daily usage limit. Please wait 2 hours before trying again.";
        assert!(is_retryable_empty_response(raw));
        let frag = "e reached the daily usage limit. Please wait 2 hours before trying again.";
        assert!(is_retryable_empty_response(frag));
    }

    #[test]
    fn chatgpt_german_usage_limit_is_recognised_as_unavailable() {
        assert!(is_retryable_empty_response(
            "Dateien, Bilder und Datenanalyse sind nicht verfügbar, bis dein Nutzungslimit um 23:40 zurückgesetzt wird."
        ));
    }

    #[test]
    fn chatgpt_capacity_banner_is_recognised_as_unavailable() {
        let raw = "Something went wrong. If this issue persists please contact us through our help center at help.openai.com.\n\nErneut versuchen";
        assert!(is_retryable_empty_response(raw));
    }

    #[test]
    fn a_suggestion_about_rate_limiting_is_not_a_block() {
        // Abgrenzung: "Rate-Limiting einfuehren" als Verbesserungsvorschlag
        // darf NICHT als Anbieter-Block gelten, sonst filtert der Schutz echte
        // Arbeit weg. (Die Blockphrasen sind bewusst mehrwortig.)
        assert!(!is_retryable_empty_response(
            "Rate-Limiting fuer die Brain-Abfragen einfuehren, damit Anbieter-Limits nicht gerissen werden"
        ));
        assert!(!is_retryable_empty_response(
            "WEBAGENT/1 EDIT
id: e1
path: src/x.rs
---OLD---
a
---NEW---
b
---END EDIT---"
        ));
    }

    #[test]
    fn protocol_payload_containing_provider_banner_is_not_unavailable() {
        let edit = "WEBAGENT/1 EDIT
id: instrument-block-detection
path: src/browser/blocking.rs
---OLD---
const MESSAGE: &str = \"usage limit\";
---NEW---
const MESSAGE: &str = \"usage limit reached\";
---END EDIT---";
        assert!(!is_retryable_empty_response(edit));

        let json = r#"{"protocol":"webagent/1","actions":[{"id":"m","type":"message","text":"usage limit handled"}]}"#;
        assert!(!is_retryable_empty_response(json));
    }
}
