//! Lokale Ausführung der vier Managed Tools (read / bash / edit / write).
//!
//! Validierung und Exactly-once liegen bei [`crate::tools::ToolRegistry`];
//! dieser Runner schreibt Dateien / Shell und liefert einen Text für den
//! nächsten Brain-Turn (Pi-/Bridge-Semantik).

use std::path::{Path, PathBuf};

use crate::executor::{ExecutionResult, PlatformShellExecutor, ShellExecutor};
use crate::file_actions::{
    self, apply_edit_in_roots, apply_write_in_roots, read_text_in_roots,
};
use crate::shell_policy;
use crate::tools::{ManagedTool, ToolError, ToolInvocation, ToolRegistry};

/// Ergebnis eines lokalen Tool-Laufs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRunResult {
    pub id: String,
    pub name: String,
    pub ok: bool,
    /// Text, der als `[Client-Werkzeug-Ergebnis]` zurück an das Brain geht.
    pub observation: String,
    /// Kurze Detailzeile für die Chat-TUI.
    pub detail: String,
}

/// Führt validierte Managed-Tool-Aufrufe im Workspace aus.
///
/// `roots` ist die Menge der erlaubten Datei-Roots: Haupt-Repo plus die bei Git
/// registrierten Worktrees. Genau diese Menge verhindert den Umweg, den der
/// Coder am 2026-12-13 nehmen musste (Zieldateien per `bash` als `tmp_*.rs`
/// in den Repo-Root kopieren, weil `edit`/`write` den Worktree verweigerten).
pub struct ManagedToolRunner {
    registry: ToolRegistry,
    roots: Vec<PathBuf>,
    shell: PlatformShellExecutor,
}

impl ManagedToolRunner {
    /// Neuer Runner mit allen erlaubten Roots
    /// (`file_actions::allowed_workspace_roots`).
    pub fn new() -> Result<Self, String> {
        Ok(Self::with_roots(file_actions::allowed_workspace_roots()?))
    }

    /// Explizites Workspace-Root (Tests / isolierte Sessions).
    pub fn new_in(workspace: impl Into<PathBuf>) -> Self {
        Self::with_roots(vec![workspace.into()])
    }

    /// Explizite Root-Menge (Tests fuer Repo + Worktree).
    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        let mut roots = roots;
        roots.retain(|r| !r.as_os_str().is_empty());
        if roots.is_empty() {
            roots.push(PathBuf::from("."));
        }
        // Alle Roots kanonisieren, damit die Containment-Pruefung nicht an
        // Windows-Schreibweisen scheitert (`C:\x` vs. `\\?\C:\x`).
        for root in roots.iter_mut() {
            if let Ok(canonical) = root.canonicalize() {
                *root = canonical;
            }
        }
        Self {
            registry: ToolRegistry::new(),
            shell: PlatformShellExecutor::new_in(&roots[0]),
            roots,
        }
    }

    /// Primaerer Root (Shell-CWD, Anzeige).
    pub fn workspace(&self) -> &Path {
        &self.roots[0]
    }

    /// Alle erlaubten Datei-Roots.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn registry(&self) -> &ToolRegistry {
        &self.registry
    }

    /// Exactly-once-Registry zurücksetzen (z. B. nach Ctrl+N / Fresh-Chat).
    pub fn reset_registry(&mut self) {
        self.registry = ToolRegistry::new();
    }

    /// Validieren, registrieren und ausführen.
    ///
    /// Provider (Gemini/Claude) wiederholen oft `call_N`. Exactly-once bleibt
    /// in der Registry hart — hier wird die ID lokal auf `call_N__2` usw.
    /// umgebogen, damit der Loop weiterarbeiten kann statt auf
    /// „bereits ausgefuehrt“ zu scheitern.
    pub fn run(&mut self, inv: &ToolInvocation) -> ToolRunResult {
        let name = inv.tool.name().to_string();
        let (effective, remapped_from) = self.with_unique_id(inv);
        let id = effective.id.clone();
        if let Err(err) = self.registry.register(&effective) {
            return ToolRunResult {
                id,
                name,
                ok: false,
                observation: format!("tool_error: {err}"),
                detail: err.to_string(),
            };
        }
        match self.execute_registered(&effective) {
            Ok((observation, detail)) => {
                let (observation, detail) = if let Some(orig) = remapped_from.as_deref() {
                    (
                        format!(
                            "note: tool_call_id remapped {orig} -> {id} (duplicate reuse)\n{observation}"
                        ),
                        format!("id-remap {orig}->{id}; {detail}"),
                    )
                } else {
                    (observation, detail)
                };
                ToolRunResult {
                    id,
                    name,
                    ok: true,
                    observation,
                    detail,
                }
            }
            Err(err) => ToolRunResult {
                id,
                name,
                ok: false,
                observation: format!("tool_error: {err}"),
                detail: err,
            },
        }
    }

    /// Liefert eine Invocation mit noch freier ID; bei Kollision wird `__n` angehängt.
    fn with_unique_id(&self, inv: &ToolInvocation) -> (ToolInvocation, Option<String>) {
        if !self.registry.contains(&inv.id) {
            return (inv.clone(), None);
        }
        let original = inv.id.clone();
        let mut n = 2u32;
        loop {
            let candidate = format!("{}__{n}", original);
            if !self.registry.contains(&candidate) {
                let mut remapped = inv.clone();
                remapped.id = candidate;
                return (remapped, Some(original));
            }
            n = n.saturating_add(1);
            if n > 10_000 {
                // Pathologischer Fall: trotzdem eine Pseudo-ID versuchen.
                let mut remapped = inv.clone();
                remapped.id = format!(
                    "{}__{}",
                    original,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0)
                );
                return (remapped, Some(original));
            }
        }
    }

    fn execute_registered(&self, inv: &ToolInvocation) -> Result<(String, String), String> {
        match inv.tool {
            ManagedTool::Read => {
                let path = inv
                    .path
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("path").to_string())?;
                let text = read_text_in_roots(&self.roots, path).map_err(note_file_tool_denial)?;
                let detail = format!("{} chars", text.chars().count());
                Ok((text, detail))
            }
            ManagedTool::Write => {
                let path = inv
                    .path
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("path").to_string())?;
                let content = inv
                    .content
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("content").to_string())?;
                let msg =
                    apply_write_in_roots(&self.roots, path, content).map_err(note_file_tool_denial)?;
                Ok((msg.clone(), msg))
            }
            ManagedTool::Edit => {
                let path = inv
                    .path
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("path").to_string())?;
                let old = inv
                    .old_string
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("old_string").to_string())?;
                let new = inv
                    .new_string
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("new_string").to_string())?;
                let msg = apply_edit_in_roots(&self.roots, path, old, new)
                    .map_err(note_file_tool_denial)?;
                Ok((msg.clone(), msg))
            }
            ManagedTool::Bash => {
                let command = inv
                    .command
                    .as_deref()
                    .ok_or_else(|| ToolError::MissingField("command").to_string())?;
                match shell_policy::evaluate(command) {
                    shell_policy::Decision::Deny(reason) => {
                        Err(format!("shell_policy_denied: {reason}"))
                    }
                    shell_policy::Decision::Allow => {
                        let result = self.shell.execute(command, inv.timeout_seconds);
                        Ok(format_shell_observation(command, &result))
                    }
                }
            }
        }
    }
}

/// Markiert einen Containment-Deny der Datei-Tools als Umgehungsanker, damit
/// ein anschliessender `bash`-Dateischreibvorgang im Audit als `circumvented`
/// sichtbar wird. Andere Fehler (Anker nicht gefunden, UTF-8) zaehlen nicht:
/// sie sind kein Grund, auf die Shell auszuweichen.
fn note_file_tool_denial(err: String) -> String {
    if err.contains("ausserhalb erlaubter Roots") {
        shell_policy::remember_file_tool_denial(&err);
    }
    err
}

fn format_shell_observation(command: &str, result: &ExecutionResult) -> (String, String) {
    let mut parts = Vec::new();
    if !result.stdout.is_empty() {
        parts.push(result.stdout.trim_end().to_string());
    }
    if !result.stderr.is_empty() {
        parts.push(format!("stderr:\n{}", result.stderr.trim_end()));
    }
    if let Some(code) = result.exit_code {
        parts.push(format!("exit_code={code}"));
    }
    if result.timed_out {
        parts.push("timed_out=true".to_string());
    }
    if let Some(err) = &result.error {
        parts.push(format!("error={err}"));
    }
    let observation = if parts.is_empty() {
        "(no output)".to_string()
    } else {
        parts.join("\n")
    };
    let detail = match result.exit_code {
        Some(0) => format!("ok: {}", truncate(command, 48)),
        Some(code) => format!("exit {code}: {}", truncate(command, 40)),
        None if result.timed_out => "timeout".to_string(),
        None => truncate(command, 48),
    };
    (observation, detail)
}

fn truncate(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Max. Observation-Zeichen im Folge-Prompt. Ohne Kappung sprengt ein grosses
/// `read`/`bash`-Ergebnis (z.B. LESEN.MD ~20k) den Claude.ai-Composer —
/// `send_phase=content_check: Composer-Feld nicht gefunden (Timeout)`.
pub const MAX_TOOL_OBSERVATION_CHARS: usize = 8_000;

/// Formatiert ein Tool-Ergebnis für den Folge-Prompt (Bridge/T-961-Semantik).
pub fn format_tool_result_for_prompt(call_id: &str, observation: &str) -> String {
    let obs = truncate_observation(observation, MAX_TOOL_OBSERVATION_CHARS);
    format!("[Client-Werkzeug-Ergebnis] [tool_call_id: {call_id}]\n{obs}")
}

fn truncate_observation(observation: &str, max: usize) -> String {
    let count = observation.chars().count();
    if count <= max {
        return observation.to_string();
    }
    let keep = max.saturating_sub(64);
    let mut out: String = observation.chars().take(keep).collect();
    out.push_str("\n…[truncated; ");
    out.push_str(&(count - keep).to_string());
    out.push_str(" Zeichen weggelassen — fuer Browser-Composer]");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp_workspace() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "webagent-tool-runner-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn inv_read(id: &str, path: &str) -> ToolInvocation {
        ToolInvocation {
            tool: ManagedTool::Read,
            id: id.to_string(),
            command: None,
            path: Some(path.to_string()),
            old_string: None,
            new_string: None,
            content: None,
            timeout_seconds: 30.0,
        }
    }

    fn inv_write(id: &str, path: &str, content: &str) -> ToolInvocation {
        ToolInvocation {
            tool: ManagedTool::Write,
            id: id.to_string(),
            command: None,
            path: Some(path.to_string()),
            old_string: None,
            new_string: None,
            content: Some(content.to_string()),
            timeout_seconds: 30.0,
        }
    }

    fn inv_edit(id: &str, path: &str, old: &str, new: &str) -> ToolInvocation {
        ToolInvocation {
            tool: ManagedTool::Edit,
            id: id.to_string(),
            command: None,
            path: Some(path.to_string()),
            old_string: Some(old.to_string()),
            new_string: Some(new.to_string()),
            content: None,
            timeout_seconds: 30.0,
        }
    }

    fn inv_bash(id: &str, command: &str) -> ToolInvocation {
        ToolInvocation {
            tool: ManagedTool::Bash,
            id: id.to_string(),
            command: Some(command.to_string()),
            path: None,
            old_string: None,
            new_string: None,
            content: None,
            timeout_seconds: 30.0,
        }
    }

    #[test]
    fn write_read_edit_roundtrip() {
        let root = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&root);
        let w = runner.run(&inv_write("w1", "note.txt", "hello\n"));
        assert!(w.ok, "{}", w.observation);
        let r = runner.run(&inv_read("r1", "note.txt"));
        assert!(r.ok, "{}", r.observation);
        assert_eq!(r.observation, "hello\n");
        let e = runner.run(&inv_edit("e1", "note.txt", "hello", "hola"));
        assert!(e.ok, "{}", e.observation);
        let r2 = runner.run(&inv_read("r2", "note.txt"));
        assert!(r2.observation.contains("hola"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_tool_id_is_remapped_and_runs() {
        let root = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&root);
        assert!(runner.run(&inv_write("call_11", "a.txt", "x")).ok);
        let second = runner.run(&inv_write("call_11", "b.txt", "y"));
        assert!(second.ok, "{}", second.observation);
        assert_eq!(second.id, "call_11__2");
        assert!(second
            .observation
            .contains("remapped call_11 -> call_11__2"));
        assert_eq!(fs::read_to_string(root.join("b.txt")).unwrap(), "y");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bash_echo_ok() {
        let root = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&root);
        let out = runner.run(&inv_bash("b1", "echo tool-runner-ok"));
        assert!(out.ok, "{}", out.observation);
        assert!(
            out.observation.contains("tool-runner-ok"),
            "{}",
            out.observation
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn second_root_is_writable_but_foreign_dir_is_not() {
        // Reales Szenario: Haupt-Repo + Coder-Worktree als zwei Roots.
        let primary = tmp_workspace();
        let worktree = tmp_workspace();
        let foreign = tmp_workspace();
        let mut runner =
            ManagedToolRunner::with_roots(vec![primary.clone(), worktree.clone()]);

        let in_worktree = worktree.join("src").join("lib.rs");
        let w = runner.run(&inv_write(
            "w1",
            in_worktree.to_str().unwrap(),
            "fn a() {}\n",
        ));
        assert!(w.ok, "{}", w.observation);
        let e = runner.run(&inv_edit(
            "e1",
            in_worktree.to_str().unwrap(),
            "fn a() {}",
            "fn b() {}",
        ));
        assert!(e.ok, "{}", e.observation);
        assert_eq!(fs::read_to_string(&in_worktree).unwrap(), "fn b() {}\n");
        let r = runner.run(&inv_read("r1", in_worktree.to_str().unwrap()));
        assert!(r.ok, "{}", r.observation);

        let foreign_file = foreign.join("secret.txt");
        fs::write(&foreign_file, "x").unwrap();
        let denied = runner.run(&inv_read("r2", foreign_file.to_str().unwrap()));
        assert!(!denied.ok, "{}", denied.observation);
        assert!(denied.observation.contains("ausserhalb"), "{}", denied.observation);

        let _ = fs::remove_dir_all(&primary);
        let _ = fs::remove_dir_all(&worktree);
        let _ = fs::remove_dir_all(&foreign);
    }

    #[test]
    fn format_tool_result_truncates_large_observation() {
        let big = "ä".repeat(MAX_TOOL_OBSERVATION_CHARS + 200);
        let s = format_tool_result_for_prompt("call_9", &big);
        assert!(s.contains("call_9"));
        assert!(s.contains("truncated"));
        assert!(s.chars().count() < big.chars().count());
        assert!(s.chars().count() <= MAX_TOOL_OBSERVATION_CHARS + 120);
    }

    #[test]
    fn format_tool_result_label() {
        let s = format_tool_result_for_prompt("call_1", "PI_OK");
        assert!(s.contains("[Client-Werkzeug-Ergebnis]"));
        assert!(s.contains("[tool_call_id: call_1]"));
        assert!(s.contains("PI_OK"));
    }

    #[test]
    fn reset_registry_allows_reuse() {
        let root = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&root);
        assert!(runner.run(&inv_write("w1", "a.txt", "1")).ok);
        runner.reset_registry();
        // same id after reset — write to new path (a.txt exists)
        let again = runner.run(&inv_write("w1", "b.txt", "2"));
        assert!(again.ok, "{}", again.observation);
        let _ = fs::remove_dir_all(&root);
    }
}
