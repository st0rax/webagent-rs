//! Senden einer Nachricht in den Composer plus Absende-Beweis
//! (`verify_submitted`) und Block-Banner-Erkennung waehrend des Sendens.
//!
//! T-1035: Monolith `send.rs` in `attach` / `submit` / `diagnostics` zerlegt.
//! Sibling-Zugriff: `send_generic` und `detect_block_banner` sind `pub(crate)`,
//! weil `backend` und `verify` sie aufrufen.

mod attach;
mod diagnostics;
mod submit;

#[cfg(test)]
mod tests;

use webagent_core::brain::BrainBackend;
use webagent_core::inference_types::BrowserAttachment;

use super::submission_proof::submission_is_proven;
use super::WebBrainBackend;

/// Wie viele 250-ms-Runden auf den Absende-Beweis gewartet wird.
///
/// Bis zum 05.08.2026 waren es fest 12 Runden = 3 Sekunden, unabhaengig von der
/// Nachrichtenlaenge. Bei grossen Eingaben reicht das nicht: der Browser muss
/// erst eine riesige Eingabe verarbeiten und rendern, bevor ein Beweis (neue
/// Antwort, Stop-Knopf, URL-Wechsel) ueberhaupt entstehen kann.
///
/// Gemessen: eine 200.000-Zeichen-Nachricht an claude ging um 17:41 durch und
/// scheiterte um 18:58 an derselben Stelle — dazwischen lag nur Last auf der
/// Maschine. Ein zeitabhaengiger Fehlschlag sieht wie eine Ablehnung aus und
/// hat die Laengenmessung stundenlang in die Irre gefuehrt: gemeldet wurde
/// „Absenden fehlgeschlagen", gemeint war „zu frueh aufgegeben".
///
/// Eine Runde je 10.000 Zeichen obendrauf, gedeckelt bei 30 Sekunden — lieber
/// einmal laenger warten als eine Grenze erfinden, die es nicht gibt.
pub fn submit_verify_rounds(prompt_chars: usize) -> u32 {
    const BASE: u32 = 32;
    const MAX: u32 = 120;
    let extra = (prompt_chars / 10_000) as u32;
    BASE.saturating_add(extra).min(MAX)
}

/// Marker im Fehlertext, an dem Aufrufer eine Ablehnung per DEAKTIVIERTEM
/// Absendeknopf erkennen — im Unterschied zu einem echten Harness-Fehler.
///
/// Ein Marker im String ist die haessliche Loesung; richtig waere eine
/// Fehlervariante. Die kommt mit der thiserror-Umstellung, bis dahin ist ein
/// EINE Stelle definierender Marker besser als der Textvergleich, den sich
/// sonst jeder Aufrufer selbst zusammenbaut.
pub const SEND_DISABLED_MARKER: &str = "ABSENDEKNOPF_DEAKTIVIERT";

/// `true`, wenn der Fehler eine Ablehnung per deaktiviertem Absendeknopf ist.
pub fn is_send_disabled_error(message: &str) -> bool {
    message.contains(SEND_DISABLED_MARKER)
}

/// Nur kurze Prompts duerfen als letzter Ausweg einzeln nachgetippt werden.
///
/// T-1014: `type_text_char_by_char` ist ein PageDriver-Aufruf PRO ZEICHEN.
/// Bei 43.609 Zeichen war der Composer nach >5 min noch leer; der Client
/// trennte die Verbindung, `sends=0`. Bis 256 Zeichen bleibt der Weg als
/// ProseMirror-Registerierung erhalten, darueber wird nur noch chunk-basiert
/// `insert_text` (2.000 Zeichen je Block) verwendet.
pub const SHORT_PROMPT_TYPE_CHARS: usize = 256;

/// Entscheidungshilfe fuer den Nachtipp-Fallback (rein, testbar).
pub fn char_by_char_fallback_for(text: &str) -> bool {
    text.chars().count() <= SHORT_PROMPT_TYPE_CHARS
}

/// Composer leer + kein Absende-Beweis → Draft neu setzen statt Send zu ueberspringen.
///
/// DeepSeek (2026-12-07): Enter leert den Editor ohne Absenden; die alte Schleife
/// behandelte das als „in flight“ und klickte den Send-Button nie.
pub fn should_refill_after_unproven_empty(holds_text: bool, submission_proven: bool) -> bool {
    !holds_text && !submission_proven
}

impl WebBrainBackend {
    /// T-939: Brains waehlen Sende-/Attach-Strategien ueber deklarative Daten
    /// in ihrer Selektordatei statt ueber brain_id-Verzweigungen im Code.
    /// Ein Wahrheits-Key (Markierwert) ist gesetzt wenn er Eintraege hat.
    fn strat_flag(&self, key: &str) -> bool {
        !self.sel(key).is_empty()
    }

    /// Erster Eintrag eines Strategie-Keys als Zeichenkette (z.B.
    /// `attach_image_mode_segment: ["Vision"]`), sonst `None`.
    fn strat_first(&self, key: &str) -> Option<String> {
        self.sel(key).first().cloned()
    }

    /// Erster Miller-Eintrag eines Strategie-Keys als ganze Zahl (z.B.
    /// `attach_settle_ms: ["1500"]`), sonst `default`.
    fn strat_ms(&self, key: &str, default: u64) -> u64 {
        self.sel(key)
            .first()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    }

    /// Haengt optionale Dateien an den Composer und sendet danach die
    /// Nachricht ueber den provider-spezifischen Pfad. Die Dateiuebergabe
    /// erfolgt bewusst ueber ein vorhandenes `input[type=file]`: dadurch wird
    /// kein nativer Dateidialog geoeffnet, der den WebView blockieren wuerde.
    pub(crate) fn send_with_attachments(
        &mut self,
        text: &str,
        attachments: &[BrowserAttachment],
    ) -> Result<i32, String> {
        // T-936: jeder Sendevorgang startet mit einer frischen Turn-Beobachtung;
        // send_generic füllt dann Phase/Metriken, record_event konsumiert sie.
        webagent_core::brain_score::set_pending_turn(
            webagent_core::brain_score::TurnObservation::default(),
        );
        if !attachments.is_empty() {
            self.prepare_attachment_mode(attachments)?;
            self.attach_files(attachments)?;
        }
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[upload] attachment phase complete; entering send path");
        }
        self.send(text)
    }
}
