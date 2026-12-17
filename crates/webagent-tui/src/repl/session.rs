//! Sitzungs- und Brain-Zustand der REPL: `ReplSession` und `SessionStats`.
//!
//! Aus `repl::mod` extrahiert (T-1081) — reine Moves, keine Logikänderung.
//! Geschwistermodule (`banner`, `slash`, `run`, …) greifen über `pub(crate)`
//! auf Felder und Methoden zu, weil `ReplSession` hier definiert ist.

use std::collections::BTreeSet;

use webagent_api::source_scope::SourceScope;
use webagent_controller::controller::AgentController;
use webagent_controller::memory::MemoryStore;
use webagent_core::brain::{BrainBackend, SessionState};
use webagent_core::config::data_dir;
use webagent_core::executor::PlatformShellExecutor;
use webagent_transport::browser::WebBrainBackend;

/// Zähler für die Abschluss-Zusammenfassung (qwen-code-Vorbild). Web-Chats
/// liefern keine echten Token-Zahlen, daher Schätzung über Zeichen/4.
#[derive(Default)]
pub(crate) struct SessionStats {
    pub(crate) tasks: u32,
    pub(crate) tasks_ok: u32,
    pub(crate) tasks_failed: u32,
    pub(crate) cycles: u32,
    pub(crate) chats: u32,
    pub(crate) swarms: u32,
    pub(crate) chars_in: usize,
    pub(crate) chars_out: usize,
    pub(crate) brains_used: BTreeSet<String>,
}

impl SessionStats {
    pub(crate) fn requests(&self) -> u32 {
        self.tasks + self.chats + self.swarms
    }
}

/// Eine laufende REPL-Sitzung mit einem aktiven Brain und eigenem Speicher.
pub(crate) struct ReplSession {
    pub(crate) brain_id: String,
    pub(crate) controller: AgentController<WebBrainBackend, PlatformShellExecutor>,
    pub(crate) headless: bool,
    pub(crate) resume: Option<String>,
    pub(crate) memory: MemoryStore,
    pub(crate) brain_open: bool,
    /// Stehendes Ziel: wird jeder autonomen Aufgabe als Kontext vorangestellt.
    pub(crate) goal: Option<String>,
    /// Zähler für die Abschluss-Zusammenfassung beim Beenden.
    pub(crate) stats: SessionStats,
    /// Manuelle Quellenwahl (T-602), Session-Scope.
    pub(crate) source_scope: SourceScope,
}

impl ReplSession {
    pub(crate) fn new(brain_id: &str, headless: bool) -> Result<Self, String> {
        let backend = WebBrainBackend::from_config(brain_id)?;
        let executor = PlatformShellExecutor::new();
        let controller = AgentController::with_data_dir(backend, executor, 100, data_dir());
        let memory_path = data_dir().join("memory.jsonl");
        Ok(Self {
            brain_id: brain_id.to_string(),
            controller,
            headless,
            resume: None,
            memory: MemoryStore::new(memory_path),
            brain_open: false,
            goal: None,
            stats: SessionStats::default(),
            source_scope: SourceScope::load_default(),
        })
    }

    pub(crate) fn brain_mut(&mut self) -> &mut WebBrainBackend {
        self.controller.brain_mut()
    }

    pub(crate) fn brain(&self) -> &WebBrainBackend {
        self.controller.brain()
    }

    pub(crate) fn start_brain(&mut self) -> Result<SessionState, String> {
        if !self.brain_open {
            let headless = self.headless;
            self.brain_mut().start(headless)?;
            self.brain_open = true;
        }
        let timeout = resolve_timeout("ensure_ready", &self.brain_id, "", None);
        Ok(self
            .brain_mut()
            .ensure_ready(timeout)
            .unwrap_or(SessionState::Error))
    }

    pub(crate) fn stop_brain(&mut self) -> Result<(), String> {
        if self.brain_open {
            self.brain_mut().stop()?;
            self.brain_open = false;
        }
        Ok(())
    }

    pub(crate) fn shutdown(&mut self) -> Result<(), String> {
        self.stop_brain()
    }

    /// Kurzbeschreibung des Login-/Session-Zustands eines Brains.
    pub(crate) fn state_label(state: SessionState) -> &'static str {
        match state {
            SessionState::Ready => "angemeldet",
            SessionState::LoginRequired => "Login nötig (/login)",
            SessionState::Cloudflare => "Cloudflare-Prüfung",
            // Wortwahl ist hier keine Kosmetik: der Breaker entscheidet ueber
            // Textsuche, und das Wort „login" macht daraus eine harte Sperre
            // ueber sechs Stunden. Ein fehlender Nachweis ist aber kein Beleg
            // fuer eine Anmelde-Wand — er darf nur weich sperren. Der Test
            // `unbestimmt_sperrt_nicht_hart` haelt das fest.
            SessionState::Unbestimmt => "Seite nicht bereit — kein Anmelde-Nachweis gefunden",
            SessionState::Error => "nicht erreichbar",
        }
    }
}

use webagent_core::timeouts::resolve_timeout;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repl::text::{fmt_duration, fmt_est_tokens};

    #[test]
    fn session_summary_formatting() {
        assert_eq!(fmt_duration(12), "12s");
        assert_eq!(fmt_duration(245), "4m 05s");
        assert_eq!(fmt_duration(3723), "1h 02m 03s");
        assert_eq!(fmt_est_tokens(120), "≈30");
        assert_eq!(fmt_est_tokens(8_400), "≈2.1k");

        let mut s = SessionStats::default();
        assert_eq!(s.requests(), 0);
        s.tasks = 2;
        s.chats = 3;
        s.swarms = 1;
        assert_eq!(s.requests(), 6);
    }
}
