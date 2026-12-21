//! Scriptbarer Page-Driver für Unit-Tests (kein echter Browser).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::page_driver::{PageDriver, PageDriverError, Result};

type ScriptMap = HashMap<String, Value>;

/// Geteilte, scriptbare Zustandsbasis für einen oder mehrere Mock-Tabs.
#[derive(Debug, Clone, Default)]
pub struct MockPageState {
    inner: Arc<Mutex<MockStateInner>>,
}

#[derive(Debug, Default)]
struct MockStateInner {
    url: String,
    scripts: ScriptMap,
    navigate_delay: Duration,
    /// D-2 (Runde 2): Verzoegerung jeder Auswertung. Damit laesst sich ein
    /// langsamer Treiber nachstellen — der Gate-Test belegt damit, dass die
    /// Deadline den Stall-Pfad beendet, statt die zweite Stufe zu proben.
    eval_delay: Duration,
    /// PNG-Ausgabe von `capture_png`; `None` = kein Bild (Trailing-Verhalten).
    png: Option<Vec<u8>>,
    /// Antwortfolgen: jeder Aufruf nimmt den naechsten Wert, der letzte bleibt
    /// stehen. Ohne das kann ein Test keinen Zustandswechsel nachstellen —
    /// „vorher" und „nachher" waeren zwangslaeufig derselbe Wert, und jede
    /// Vorher/Nachher-Pruefung sähe im Test aus wie ein Fehlschlag.
    sequences: HashMap<String, Vec<Value>>,
    /// Count + coordinates of `move_pointer` calls (wake_renderer tests).
    pointer_moves: Vec<(f64, f64)>,
    /// Fallback when no exact `on_eval` / sequence matches (attach probes).
    default_eval: Option<Value>,
    /// Recorded `set_file_input_files` payloads (name list per call).
    file_uploads: Vec<Vec<String>>,
    /// Whether `set_file_input_files` succeeds (`true`) or returns NotAvailable.
    file_upload_ok: bool,
    /// Recorded `insert_text` payloads, one entry per call (chunked-fill tests).
    inserted_texts: Vec<String>,
    /// Recorded `press_key` calls (key, code, virtual_key, text) — T-937
    /// Tastatur-Fokusweg: Tests zaehlen die Tab-Drucke vor der Verifikation.
    pressed_keys: Vec<(String, String, i64, String)>,
    /// Every evaluated expression, in order — T-948: belegt, dass ein
    /// Zustimmungsknopf nie auch nur anvisiert wurde.
    evaluated: Vec<String>,
}

impl MockPageState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_url(self, url: impl Into<String>) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.url = url.into();
        }
        self
    }

    pub fn with_png(self, bytes: Vec<u8>) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.png = Some(bytes);
        }
        self
    }

    /// Registriert eine feste Antwort für ein exaktes JS-Expression.
    pub fn on_eval(self, expression: impl Into<String>, value: Value) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.scripts.insert(expression.into(), value);
        }
        self
    }

    /// Registriert eine feste Antwort **in place** (D-2 Runde 2).
    ///
    /// Der Reveal-Test braucht das: nach dem Reveal „antwortet" der Renderer
    /// plötzlich — ohne den Zustand zu ersetzen.
    pub fn set_eval(&self, expression: impl Into<String>, value: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.scripts.insert(expression.into(), value);
        }
    }

    /// Registriert eine Antwortfolge für ein exaktes JS-Expression: der erste
    /// Aufruf liefert `values[0]`, der zweite `values[1]` usw.; ist die Folge
    /// aufgebraucht, bleibt der letzte Wert stehen.
    pub fn on_eval_seq(self, expression: impl Into<String>, values: Vec<Value>) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.sequences.insert(expression.into(), values);
        }
        self
    }

    pub fn navigate_delay(self, delay: Duration) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.navigate_delay = delay;
        }
        self
    }

    /// D-2 (Runde 2): jede Auswertung verzoegert sich um `delay`.
    pub fn with_eval_delay(self, delay: Duration) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.eval_delay = delay;
        }
        self
    }

    /// Unmatched `evaluate` expressions return this value (attach/upload tests).
    pub fn with_default_eval(self, value: Value) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.default_eval = Some(value);
        }
        self
    }

    /// Configure whether `set_file_input_files` succeeds for this mock.
    pub fn with_file_upload_ok(self, ok: bool) -> Self {
        if let Ok(mut g) = self.inner.lock() {
            g.file_upload_ok = ok;
        }
        self
    }

    /// How often `set_file_input_files` was invoked (trusted CDP upload path).
    pub fn set_file_input_files_calls(&self) -> usize {
        self.inner.lock().map(|g| g.file_uploads.len()).unwrap_or(0)
    }

    /// File names from each `set_file_input_files` call.
    pub fn set_file_input_files_names(&self) -> Vec<Vec<String>> {
        self.inner
            .lock()
            .map(|g| g.file_uploads.clone())
            .unwrap_or_default()
    }

    /// How many times `move_pointer` was called on drivers sharing this state.
    pub fn move_pointer_calls(&self) -> usize {
        self.inner
            .lock()
            .map(|g| g.pointer_moves.len())
            .unwrap_or(0)
    }

    /// Coordinates recorded by `move_pointer` (wake_renderer alternates 1/1 and 2/2).
    pub fn move_pointer_coords(&self) -> Vec<(f64, f64)> {
        self.inner
            .lock()
            .map(|g| g.pointer_moves.clone())
            .unwrap_or_default()
    }

    /// Aktuelle URL des geteilten Mock-Tabs — belegt, ob eine Navigation
    /// **wirklich** stattgefunden hat (D-2: kein Navigieren in einen
    /// eingefrorenen Renderer).
    pub fn current_url(&self) -> String {
        self.inner.lock().map(|g| g.url.clone()).unwrap_or_default()
    }

    /// How often `insert_text` was invoked on drivers sharing this state.
    pub fn insert_text_calls(&self) -> usize {
        self.inner
            .lock()
            .map(|g| g.inserted_texts.len())
            .unwrap_or(0)
    }

    /// Payload of each `insert_text` call, in order (chunked-fill tests).
    pub fn insert_text_payloads(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|g| g.inserted_texts.clone())
            .unwrap_or_default()
    }

    /// How often `press_key` was invoked on drivers sharing this state.
    pub fn press_key_calls(&self) -> usize {
        self.inner.lock().map(|g| g.pressed_keys.len()).unwrap_or(0)
    }

    /// Keys pressed via `press_key`, in order (Tastatur-Fokus-Tests, T-937).
    pub fn press_key_payloads(&self) -> Vec<(String, String, i64, String)> {
        self.inner
            .lock()
            .map(|g| g.pressed_keys.clone())
            .unwrap_or_default()
    }

    /// Wie oft ein exaktes JS-Expression ausgewertet wurde (T-948).
    pub fn eval_count_for(&self, expression: &str) -> usize {
        self.inner
            .lock()
            .map(|g| g.evaluated.iter().filter(|e| *e == expression).count())
            .unwrap_or(0)
    }
}

/// Mock-Implementierung von [`PageDriver`] — Antworten per `MockPageState::on_eval`.
pub struct MockPageDriver {
    state: MockPageState,
}

impl MockPageDriver {
    pub fn new(state: MockPageState) -> Self {
        Self { state }
    }
}

impl PageDriver for MockPageDriver {
    fn evaluate(&mut self, expression: &str) -> Result<Value> {
        // Die Verzoegerung wird **ausserhalb** der Sperre abgewartet — sonst
        // blockiert ein langsamer Mock die Zustandsabfrage des Tests.
        let delay = {
            let guard = self
                .state
                .inner
                .lock()
                .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
            guard.eval_delay
        };
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        let mut guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        guard.evaluated.push(expression.to_string());
        if let Some(seq) = guard.sequences.get_mut(expression) {
            if seq.len() > 1 {
                return Ok(seq.remove(0));
            }
            if let Some(v) = seq.first() {
                return Ok(v.clone());
            }
        }
        if let Some(v) = guard.scripts.get(expression) {
            return Ok(v.clone());
        }
        if let Some(v) = guard.default_eval.clone() {
            return Ok(v);
        }
        Err(PageDriverError::Protocol(format!(
            "kein Mock-Skript für: {expression}"
        )))
    }

    fn navigate(&mut self, url: &str, _timeout: Duration) -> Result<()> {
        let mut guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        if !guard.navigate_delay.is_zero() {
            std::thread::sleep(guard.navigate_delay);
        }
        guard.url = url.to_string();
        Ok(())
    }

    fn current_url(&mut self) -> Result<String> {
        let guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        Ok(guard.url.clone())
    }

    fn press_key(&mut self, key: &str, code: &str, virtual_key: i64, text: &str) -> Result<()> {
        if let Ok(mut guard) = self.state.inner.lock() {
            guard.pressed_keys.push((
                key.to_string(),
                code.to_string(),
                virtual_key,
                text.to_string(),
            ));
        }
        Ok(())
    }

    fn insert_text(&mut self, text: &str) -> Result<()> {
        if let Ok(mut guard) = self.state.inner.lock() {
            guard.inserted_texts.push(text.to_string());
        }
        Ok(())
    }

    fn click_at(&mut self, _x: f64, _y: f64) -> Result<()> {
        Ok(())
    }

    fn click_at_trusted(&mut self, _x: f64, _y: f64) -> Result<()> {
        Ok(())
    }

    fn move_pointer(&mut self, x: f64, y: f64) -> Result<()> {
        let mut guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        guard.pointer_moves.push((x, y));
        Ok(())
    }

    fn set_file_input_files(&mut self, files: &[(String, Vec<u8>)]) -> Result<()> {
        let mut guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        let names: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
        guard.file_uploads.push(names);
        if guard.file_upload_ok {
            Ok(())
        } else {
            Err(PageDriverError::NotAvailable(
                "Mock: Datei-Upload nicht konfiguriert".into(),
            ))
        }
    }

    fn capture_png(&mut self) -> Result<Vec<u8>> {
        let guard = self
            .state
            .inner
            .lock()
            .map_err(|_| PageDriverError::Protocol("Mock-Sperre verloren".into()))?;
        guard
            .png
            .clone()
            .ok_or_else(|| PageDriverError::Protocol("kein PNG im Mock hinterlegt".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Instant;

    #[test]
    fn mock_eval_and_navigate() {
        let state = MockPageState::new()
            .with_url("about:blank")
            .on_eval("1+1", json!(2));
        let mut driver = MockPageDriver::new(state);
        assert_eq!(driver.evaluate("1+1").unwrap(), json!(2));
        driver
            .navigate("https://example.com", Duration::ZERO)
            .unwrap();
        assert_eq!(driver.current_url().unwrap(), "https://example.com");
    }

    #[test]
    fn mock_missing_script_errors() {
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(driver.evaluate("missing()").is_err());
    }

    #[test]
    fn mock_navigate_honors_delay() {
        let state = MockPageState::new().navigate_delay(Duration::from_millis(30));
        let mut driver = MockPageDriver::new(state);
        let start = Instant::now();
        driver.navigate("https://a.test", Duration::ZERO).unwrap();
        assert!(start.elapsed() >= Duration::from_millis(25));
    }

    #[test]
    fn mock_records_set_file_input_files_when_enabled() {
        let state = MockPageState::new().with_file_upload_ok(true);
        let mut driver = MockPageDriver::new(state.clone());
        driver
            .set_file_input_files(&[("a.png".into(), vec![1, 2, 3])])
            .unwrap();
        assert_eq!(state.set_file_input_files_calls(), 1);
        assert_eq!(
            state.set_file_input_files_names(),
            vec![vec!["a.png".to_string()]]
        );
    }

    #[test]
    fn mock_default_eval_covers_unscripted_probes() {
        let state = MockPageState::new().with_default_eval(json!(0));
        let mut driver = MockPageDriver::new(state);
        assert_eq!(driver.evaluate("anything()").unwrap(), json!(0));
    }
}
