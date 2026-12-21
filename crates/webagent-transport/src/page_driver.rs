//! Abstraktion über Seitensteuerung — früher CDP (`Runtime.evaluate`, `Input.*`),
//! jetzt Embedded WebView (wry/tao) oder Mock für Unit-Tests.

use std::time::Duration;

use serde_json::Value;

/// Fehler eines Page-Drivers (CDP-freie Variante).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageDriverError {
    Launch(String),
    Protocol(String),
    Timeout(String),
    NotAvailable(String),
}

impl std::fmt::Display for PageDriverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PageDriverError::Launch(m) => write!(f, "page-launch: {m}"),
            PageDriverError::Protocol(m) => write!(f, "page-protocol: {m}"),
            PageDriverError::Timeout(m) => write!(f, "page-timeout: {m}"),
            PageDriverError::NotAvailable(m) => write!(f, "page-unavailable: {m}"),
        }
    }
}
impl std::error::Error for PageDriverError {}

pub type Result<T> = std::result::Result<T, PageDriverError>;

/// Gemeinsame API — 1:1 zum früheren `CdpClient` (synchron/blockierend).
pub trait PageDriver: Send {
    /// Wertet JS in der Seite aus (`awaitPromise`, Rückgabewert als JSON-Value).
    fn evaluate(&mut self, expression: &str) -> Result<Value>;

    /// Wertet einen Ausdruck aus, wartet auf ein eventuell zurueckgegebenes
    /// Promise und gibt dessen Wert zurueck. WebView2 braucht diesen separaten
    /// CDP-Pfad fuer Browser-Ressourcen wie `blob:`-Bilder; die normale
    /// Callback-Auswertung serialisiert Promises lediglich als `{}`.
    fn evaluate_async(&mut self, _expression: &str) -> Result<Value> {
        Err(PageDriverError::NotAvailable(
            "Asynchrone Seitenauswertung ist nicht verfuegbar".into(),
        ))
    }

    /// Convenience: JS auswerten und als String zurückgeben ("" bei null).
    fn eval_string(&mut self, expression: &str) -> Result<String> {
        Ok(self
            .evaluate(expression)?
            .as_str()
            .unwrap_or("")
            .to_string())
    }

    /// Navigiert zu einer URL und wartet auf `document.readyState`
    /// (`interactive`/`complete`). Timeout → [`PageDriverError::Timeout`],
    /// kein stilles Ok bei halbfertiger Seite.
    fn navigate(&mut self, url: &str, timeout: Duration) -> Result<()>;

    /// Navigiert zu einer URL und laedt die Seite **wirklich** neu, auch wenn
    /// die Origin bereits offen und bereit ist.
    ///
    /// Der Standardtreiber verhaelt sich wie [`PageDriver::navigate`]; der
    /// WebView2-Treiber umgeht den Soft-Reuse, damit eine konkrete
    /// Provider-Konversation wirklich geladen wird.
    fn navigate_force(&mut self, url: &str, timeout: Duration) -> Result<()> {
        self.navigate(url, timeout)
    }

    /// Aktuelle URL der Seite.
    fn current_url(&mut self) -> Result<String>;

    /// Tastendruck ans fokussierte Element (`text` z.B. `"\r"` für Enter).
    fn press_key(&mut self, key: &str, code: &str, virtual_key: i64, text: &str) -> Result<()>;

    /// Text als echtes Tippen ins fokussierte Element.
    fn insert_text(&mut self, text: &str) -> Result<()>;

    /// Ersetzt den Inhalt des fokussierten Rich-Text-Editors ueber
    /// vertrauenswuerdige Browser-Eingabe. Der Standardtreiber kann das nicht;
    /// WebView2 nutzt dafuer in-process CDP (Ctrl+A, Backspace, Shift+Enter).
    fn replace_multiline_text(&mut self, _text: &str) -> Result<()> {
        Err(PageDriverError::NotAvailable(
            "Vertrauenswuerdige Rich-Text-Ersetzung ist nicht verfuegbar".into(),
        ))
    }

    /// Linksklick an Viewport-Koordinaten.
    fn click_at(&mut self, x: f64, y: f64) -> Result<()>;

    /// Linksklick an Viewport-Koordinaten als vertrauenswuerdige CDP-Pointer-
    /// Sequenz (`Input.dispatchMouseEvent`: moved -> pressed -> released).
    ///
    /// Der einfache [`Self::click_at`] feuert synthetische DOM-Events
    /// (`isTrusted=false`). Oberflaechen, die auf trusted pointerdown lauschen
    /// (qwens Denkstufen-Menue), ignorieren die. Diese Variante geht den echten
    /// Input-Pfad der Browser-Engine — derselbe CDP-Kanal, den auch Chrome
    /// DevTools ueber die Remote-Debugging-Session nutzt, hier aber in-prozess
    /// ueber `CallDevToolsProtocolMethod` statt ueber Port/WebSocket.
    fn click_at_trusted(&mut self, x: f64, y: f64) -> Result<()>;

    /// Bewegt den Browser-Pointer ohne Klick. Haelt headed NOACTIVATE tiles
    /// (onscreen und offscreen) und lange Generierungen aktiv, ohne
    /// Seitenelemente auszuloesen — sonst friert Chromium bis zum Mouseover.
    fn move_pointer(&mut self, _x: f64, _y: f64) -> Result<()> {
        Err(PageDriverError::NotAvailable(
            "Pointer-Bewegung ist nicht verfuegbar".into(),
        ))
    }

    /// Pointer-Bewegung mit **kurzem** Kanal-Budget.
    ///
    /// D-2 (Runde 2): das Liveness-Gate darf nicht auf den Standard-Recv-
    /// Timeout (8 s) je Bewegung warten. Drei Bewegungen je Stufe, zwei
    /// Stufen und ein Schnellcheck ergaeben sonst ueber 60 s — das Gate waere
    /// dann langsamer als die Navigation (30 s), die es verhindern soll. Der
    /// Nudge ist ein Wake-Hinweis, keine Abfrage: es reicht, den Befehl
    /// abzusetzen und die Antwort nicht abzuwarten.
    ///
    /// Der Standardtreiber delegiert an [`Self::move_pointer`] (kein eigenes
    /// Budget); der WebView2-Treiber wartet hoechstens `budget`.
    fn move_pointer_bounded(&mut self, x: f64, y: f64, _budget: Duration) -> Result<()> {
        self.move_pointer(x, y)
    }

    /// Kurzer Liveness-Ping: antwortet der Renderer noch?
    ///
    /// D-2: das ist die Entscheidung vor jeder harten Navigation. Ein
    /// eingefrorener WebView2-Renderer beantwortet kein `Runtime.evaluate` —
    /// die Navigation wuerde dann das volle Navigationsbudget (30 s)
    /// verbrauchen und den Turn beenden, ohne die Ursache zu nennen.
    ///
    /// Der Standardtreiber wertet `1+1` aus (Budget der Treiber-Implementierung).
    /// Der WebView2-Treiber nutzt seinen kurzen Kanal-Timeout, damit der Ping
    /// wirklich in Sekunden endet und nicht im Eval-Budget (35 s) haengt.
    fn probe_liveness(&mut self, _budget: Duration) -> bool {
        self.evaluate("1+1")
            .ok()
            .and_then(|value| value.as_i64())
            .is_some_and(|value| value == 2)
    }

    /// Setzt lokale Bytes in das aktive `input[type=file]`, sofern der
    /// konkrete Treiber einen vertrauenswürdigen Upload-Kanal anbietet.
    ///
    /// Der Embedded-WebView-Treiber nutzt dafür den in-process-CDP-Befehl
    /// `DOM.setFileInputFiles`. Andere Treiber (z.B. der Linux-Fallback oder
    /// der Mock) melden die Fähigkeit ehrlich als nicht verfügbar; der
    /// Browser-Sender kann dann seinen Paste/Drop-Pfad versuchen.
    fn set_file_input_files(&mut self, _files: &[(String, Vec<u8>)]) -> Result<()> {
        Err(PageDriverError::NotAvailable(
            "Datei-Upload über den PageDriver ist nicht verfügbar".into(),
        ))
    }

    /// Fuegt ein Bild ueber die echte Betriebssystem-Zwischenablage in den
    /// fokussierten Composer ein. Das ist getrennt vom File-Input-Kanal, weil
    /// manche SPAs (insbesondere Kimi) den transienten Input zwar bestaetigen,
    /// den Anhang aber erst nach einem echten Ctrl-V als sendbar markieren.
    /// Der WebView2-Treiber setzt dafuer CF_DIB und loest eine vertrauenswuerdige
    /// Ctrl-V-Sequenz aus; Treiber ohne Betriebssystem-Clipboard melden die
    /// Faehigkeit ehrlich als nicht verfuegbar.
    fn paste_image_from_clipboard(&mut self, _mime_type: &str, _data: &[u8]) -> Result<()> {
        Err(PageDriverError::NotAvailable(
            "Bild-Paste ueber die Betriebssystem-Zwischenablage ist nicht verfuegbar".into(),
        ))
    }

    /// Nimmt den sichtbaren Seiteninhalt als PNG auf.
    ///
    /// Warum das hier gebraucht wird: die Fähigkeits-Vermessung über das DOM
    /// findet nur, was einen Namen trägt. Real gemessen am 2026-07-27 rendert
    /// deepseek 107 Bedienelemente als anonyme Icon-Divs — kein aria-label,
    /// kein title, kein Text. Auf einem Bild sind dieselben Knöpfe sofort
    /// erkennbar. Ein Treiber ohne Bildunterstützung meldet das ehrlich,
    /// statt ein leeres Bild zu liefern.
    fn capture_png(&mut self) -> Result<Vec<u8>> {
        Err(PageDriverError::NotAvailable(
            "Dieser PageDriver kann keine Screenshots aufnehmen".into(),
        ))
    }

    /// Nimmt einen rechteckigen CSS-Pixel-Bereich als PNG auf und liefert die
    /// vom Browser erzeugten Base64-Daten. Gedacht als CORS-unabhaengiger
    /// Fallback fuer gerenderte Bildartefakte.
    fn capture_png_clip_base64(
        &mut self,
        _x: f64,
        _y: f64,
        _width: f64,
        _height: f64,
        _scale: f64,
    ) -> Result<String> {
        Err(PageDriverError::NotAvailable(
            "Ausschnitt-Screenshot ist nicht verfuegbar".into(),
        ))
    }
}

/// Hilfsfunktion wenn das `webview`-Feature nicht kompiliert ist.
#[cfg(not(feature = "webview"))]
pub fn webview_unavailable() -> PageDriverError {
    PageDriverError::NotAvailable(
        "WebView-Feature nicht aktiviert — mit --features webview bauen".into(),
    )
}

/// Attempts to select an element using a primary selector, falling back to secondary selectors.
///
/// The function first tries the primary selector. If it fails, it tries each secondary selector
/// in order and returns the first successful match. If no exact match is found, it applies a
/// simple drift heuristic: if any selector appears as a substring in the DOM (e.g., class name
/// without prefix), it returns that selector as a drift hit. Returns `None` if no selector matches.
#[cfg(test)]
pub fn select_with_fallback(
    primary: &str,
    secondary: &[&str],
    dom_snapshot: &str,
) -> Option<String> {
    // Helper: check if a selector (exact match) appears in the DOM
    fn selector_matches_exact(selector: &str, html: &str) -> bool {
        html.contains(selector)
    }

    // Helper: check if a selector appears as a substring (drift heuristic)
    fn selector_matches_substring(selector: &str, html: &str) -> bool {
        // Remove leading '.' or '#' for substring matching (class/ID without prefix)
        let cleaned = if selector.starts_with('.') || selector.starts_with('#') {
            &selector[1..]
        } else {
            selector
        };
        html.contains(cleaned)
    }

    // Try primary selector (exact match)
    if selector_matches_exact(primary, dom_snapshot) {
        return Some(primary.to_string());
    }

    // Try secondary selectors (exact match) in order
    for &sel in secondary {
        if selector_matches_exact(sel, dom_snapshot) {
            return Some(sel.to_string());
        }
    }

    // Drift heuristic: if no exact match, try substring matches
    // Check primary first (if primary fails exact but has substring match)
    if selector_matches_substring(primary, dom_snapshot) {
        return Some(primary.to_string());
    }

    // Then secondary in order
    for &sel in secondary {
        if selector_matches_substring(sel, dom_snapshot) {
            return Some(sel.to_string());
        }
    }

    None
}

#[cfg(test)]
mod select_with_fallback_tests {
    use super::*;

    #[test]
    fn primary_exact_match_returns_primary() {
        let html = r#"<div id="main"><button class="submit">Click</button></div>"#;
        let result = select_with_fallback(".submit", &[".other"], html);
        assert_eq!(result, Some(".submit".to_string()));
    }

    #[test]
    fn primary_missing_first_secondary_match_returns_secondary() {
        let html = r#"<div id="main"><span class="fallback">Hello</span></div>"#;
        let result = select_with_fallback(".missing", &[".fallback", ".other"], html);
        assert_eq!(result, Some(".fallback".to_string()));
    }

    #[test]
    fn no_exact_match_substring_drift_returns_secondary() {
        let html = r#"<div id="main"><button class="btn-primary">Click</button></div>"#;
        let result = select_with_fallback(".missing", &[".btn-primary", ".other"], html);
        assert_eq!(result, Some(".btn-primary".to_string()));
    }

    #[test]
    fn no_selectors_match_returns_none() {
        let html = r#"<div id="main">Hello</div>"#;
        let result = select_with_fallback(".missing", &[".other1", ".other2"], html);
        assert_eq!(result, None);
    }

    #[test]
    fn multiple_secondary_matches_returns_first_in_order() {
        let html = r#"<div class="first"></div><div class="second"></div>"#;
        let result = select_with_fallback(".missing", &[".first", ".second"], html);
        assert_eq!(result, Some(".first".to_string()));
    }
}
