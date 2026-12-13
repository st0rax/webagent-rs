//! Native Datei-Aktionen für das webagent/1-Protokoll: `edit` (eindeutiger
//! Anker-Ersatz) und `write` (neue Datei). Bewusst NICHT über die Shell —
//! kein Escaping-/Encoding-Risiko, präzise Fehlermeldungen als Observation.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

mod batch;
pub use batch::{apply_edit_batch, apply_edit_batch_in};

/// Ermittelt die Sicherheitsgrenze fuer native Datei-Aktionen. Innerhalb eines
/// Git-Worktrees ist das der naechste Repo-Root, sonst das aktuelle
/// Arbeitsverzeichnis. Der Rueckgabepfad ist kanonisch (Symlinks aufgeloest).
pub fn current_workspace_root() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir()
        .map_err(|e| format!("Arbeitsverzeichnis nicht ermittelbar: {e}"))?
        .canonicalize()
        .map_err(|e| format!("Arbeitsverzeichnis nicht kanonisierbar: {e}"))?;

    // Portable Windows bundles keep the cloned repository below
    // `source\\webagent-rs`, while the shell session starts at the bundle root.
    // Shell actions already address that repository explicitly; native file
    // actions must resolve the same root instead of silently using the bundle
    // directory and reporting a false "Datei nicht gefunden".
    for candidate in [
        cwd.join("source").join("webagent-rs"),
        cwd.join("webagent-rs"),
    ] {
        if candidate.join(".git").exists() {
            return candidate
                .canonicalize()
                .map_err(|e| format!("Repo-Root nicht kanonisierbar: {e}"));
        }
    }
    for ancestor in cwd.ancestors() {
        if ancestor.join(".git").exists() {
            return ancestor
                .canonicalize()
                .map_err(|e| format!("Repo-Root nicht kanonisierbar: {e}"));
        }
    }
    Ok(cwd)
}

/// Alle Roots, in denen native Datei-Aktionen arbeiten duerfen.
///
/// Der erste Eintrag ist immer der Primaer-Root (`current_workspace_root`).
/// Danach folgen die bei Git registrierten Worktrees desselben Repos und
/// zuletzt explizite Zusatz-Roots aus `WEBAGENT_EXTRA_ROOTS` (durch `;`
/// getrennt).
///
/// # Warum das eine Liste ist
///
/// `AGENTS.md` §0 verlangt fuer parallele Arbeit getrennte Worktrees. Mit nur
/// EINEM Root schickte der Auftrag den Coder in einen Pfad, den `edit`/`write`
/// verweigerten - er wich auf `bash` aus, kopierte die Zieldateien als
/// `tmp_*.rs` in den Repo-Root und hinterliess damit genau den Dreck, den die
/// Abnahme ("working tree clean") verbietet. Die Sperre kostete Sicherheit,
/// statt sie zu bringen. Ein Worktree desselben Repos ist kein Fremdgebiet.
///
/// Nicht enthalten sind fremde Verzeichnisse: `C:\Windows` bleibt verboten.
pub fn allowed_workspace_roots() -> Result<Vec<PathBuf>, String> {
    let primary = canonical_root(&current_workspace_root()?)?;
    let mut roots = vec![primary.clone()];
    for worktree in registered_worktrees(&primary) {
        if worktree.is_dir() && !roots.contains(&worktree) {
            roots.push(worktree);
        }
    }
    for extra in extra_roots_from_env() {
        let Ok(canonical) = extra.canonicalize() else {
            continue;
        };
        if canonical.is_dir() && !roots.contains(&canonical) {
            roots.push(canonical);
        }
    }
    Ok(roots)
}

/// Verzeichnis mit den gemeinsamen Git-Metadaten (`<repo>/.git`). Funktioniert
/// auch, wenn `root` selbst ein verlinkter Worktree ist (dort ist `.git` eine
/// Datei mit `gitdir: ...`).
fn git_common_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return dot_git.canonicalize().ok();
    }
    let content = fs::read_to_string(&dot_git).ok()?;
    let target = content.trim().strip_prefix("gitdir:")?.trim();
    let target = PathBuf::from(target.replace('\\', "/"));
    let target = if target.is_absolute() {
        target
    } else {
        root.join(target)
    };
    // Verlinkter Worktree: <common>/.git/worktrees/<name> -> <common>/.git
    let mut cursor = target.as_path();
    while let Some(parent) = cursor.parent() {
        if parent.file_name().map(|n| n == ".git").unwrap_or(false) {
            return Some(parent.to_path_buf());
        }
        cursor = parent;
    }
    None
}

/// Aus `<repo>/.git/worktrees/*/gitdir` die Arbeitsverzeichnisse aller
/// registrierten Worktrees. Kein Prozessaufruf: reines Dateisystem, damit es
/// auch im laufenden Browser-Turn billig und offline ist.
fn registered_worktrees(root: &Path) -> Vec<PathBuf> {
    let Some(common) = git_common_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // Der Haupt-Worktree gehoert dazu, wenn `root` selbst ein verlinkter ist.
    if let Some(main) = common.parent().and_then(|p| p.canonicalize().ok()) {
        out.push(main);
    }
    let Ok(entries) = fs::read_dir(common.join("worktrees")) else {
        return out;
    };
    for entry in entries.flatten() {
        let Ok(content) = fs::read_to_string(entry.path().join("gitdir")) else {
            continue;
        };
        let target = PathBuf::from(content.trim().replace('\\', "/"));
        // `gitdir` zeigt auf <worktree>/.git; der Worktree ist dessen Elternordner.
        let dir = target
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| target.clone());
        if let Ok(canonical) = dir.canonicalize() {
            if canonical.is_dir() && !out.contains(&canonical) {
                out.push(canonical);
            }
        }
    }
    out
}

fn extra_roots_from_env() -> Vec<PathBuf> {
    std::env::var("WEBAGENT_EXTRA_ROOTS")
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Prueft die Schreibweise eines Pfads. `..` ist ausdruecklich erlaubt: die
/// Sicherheitsgrenze ist das aufgeloeste Ziel (`ensure_inside_any`), nicht die
/// Syntax. Ein Verbot von `..` hat den Coder nur dazu gebracht, per Shell zu
/// kopieren - also den ungeprueften Weg zu nehmen.
fn reject_traversal(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("leerer Dateipfad ist nicht erlaubt".to_string());
    }
    if path.components().any(|c| matches!(c, Component::Prefix(_))) && !path.is_absolute() {
        return Err(format!(
            "laufwerksrelativer/praefixierter Pfad ist nicht erlaubt: {}",
            path.display()
        ));
    }
    #[cfg(windows)]
    for component in path.components() {
        if let Component::Normal(name) = component {
            let value = name.to_string_lossy();
            if value.contains("..") && value.trim_end_matches(['.', ' ']).is_empty() {
                return Err(format!(
                    "Windows-Pfadkomponente kann als Traversal normalisiert werden: {}",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

fn canonical_root(root: &Path) -> Result<PathBuf, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("Workspace-Root {} nicht kanonisierbar: {e}", root.display()))?;
    if !root.is_dir() {
        return Err(format!(
            "Workspace-Root ist kein Verzeichnis: {}",
            root.display()
        ));
    }
    Ok(root)
}

fn candidate_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// Sicherheitsgrenze: das aufgeloeste Ziel muss in EINEM der erlaubten Roots
/// liegen. Die Meldung nennt alle Roots, damit ein Brain beim naechsten Versuch
/// den richtigen Pfad waehlt statt zu raten.
fn ensure_inside_any(roots: &[PathBuf], canonical: &Path, supplied: &Path) -> Result<(), String> {
    if roots
        .iter()
        .any(|root| canonical == root || canonical.starts_with(root))
    {
        return Ok(());
    }
    let liste = roots
        .iter()
        .map(|r| r.display().to_string())
        .collect::<Vec<_>>()
        .join(" | ");
    Err(format!(
        "Dateipfad liegt ausserhalb erlaubter Roots: {} (aufgeloest: {}). Erlaubt: {}",
        supplied.display(),
        canonical.display(),
        liste
    ))
}

/// Loest einen vorhandenen Zielpfad inklusive Symlinks auf und stellt sicher,
/// dass sein tatsaechliches Ziel innerhalb eines erlaubten Roots liegt.
fn resolve_existing_any(roots: &[PathBuf], path: &Path) -> Result<PathBuf, String> {
    reject_traversal(path)?;
    let base = roots
        .first()
        .ok_or_else(|| "kein Workspace-Root konfiguriert".to_string())?;
    let candidate = candidate_path(base, path);
    if fs::symlink_metadata(&candidate).is_err() {
        return Err(format!(
            "Datei nicht gefunden: {}. Fuer neue Dateien die write-Action nutzen.",
            path.display()
        ));
    }
    let canonical = candidate.canonicalize().map_err(|e| {
        format!(
            "Dateipfad {} nicht kanonisierbar oder nicht vorhanden: {e}",
            path.display()
        )
    })?;
    ensure_inside_any(roots, &canonical, path)?;
    if roots.iter().any(|root| canonical == *root) {
        return Err("Workspace-Root selbst ist keine bearbeitbare Datei".to_string());
    }
    Ok(canonical)
}

/// Validiert einen noch nicht vorhandenen Zielpfad ueber seinen naechsten
/// existierenden Elternpfad. Dadurch werden auch Symlink-Escapes in bereits
/// vorhandenen Elternverzeichnissen erkannt.
fn resolve_new_any(roots: &[PathBuf], path: &Path) -> Result<PathBuf, String> {
    reject_traversal(path)?;
    let base = roots
        .first()
        .ok_or_else(|| "kein Workspace-Root konfiguriert".to_string())?;
    let candidate = candidate_path(base, path);

    if fs::symlink_metadata(&candidate).is_ok() {
        return Err(format!(
            "write fehlgeschlagen: {} existiert bereits. Bestehende Dateien mit der edit-Action aendern.",
            path.display()
        ));
    }

    let mut existing = candidate.as_path();
    while fs::symlink_metadata(existing).is_err() {
        existing = existing.parent().ok_or_else(|| {
            format!(
                "kein existierender Elternpfad fuer {} gefunden",
                path.display()
            )
        })?;
    }
    let canonical_parent = existing
        .canonicalize()
        .map_err(|e| format!("Elternpfad {} nicht kanonisierbar: {e}", existing.display()))?;
    ensure_inside_any(roots, &canonical_parent, path)?;
    if roots.iter().any(|root| candidate == *root) {
        return Err("Workspace-Root selbst ist keine neue Datei".to_string());
    }
    Ok(candidate)
}

fn resolve_existing(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let roots = vec![canonical_root(root)?];
    resolve_existing_any(&roots, path)
}

/// Liest eine vorhandene UTF-8-Textdatei relativ zum aktuellen Workspace.
pub fn read_text(path: &str) -> Result<String, String> {
    read_text_in_roots(&allowed_workspace_roots()?, path)
}

/// Liest eine vorhandene UTF-8-Textdatei innerhalb von `workspace_root`.
pub fn read_text_in(workspace_root: &Path, path: &str) -> Result<String, String> {
    let roots = vec![canonical_root(workspace_root)?];
    read_text_in_roots(&roots, path)
}

/// Wie [`read_text_in`], aber gegen eine Menge erlaubter Roots (Repo +
/// Worktrees). Das ist der Pfad, den der laufende Harness benutzt.
pub fn read_text_in_roots(roots: &[PathBuf], path: &str) -> Result<String, String> {
    let p = resolve_existing_any(roots, Path::new(path))
        .map_err(|e| format!("read fehlgeschlagen: {e}"))?;
    if !p.is_file() {
        return Err(format!("read fehlgeschlagen: Datei nicht gefunden: {path}"));
    }
    fs::read_to_string(&p)
        .map_err(|e| format!("read fehlgeschlagen: {path} nicht als UTF-8 lesbar: {e}"))
}

/// Ersetzt `old` exakt einmal durch `new` in der Datei `path`.
///
/// Fehlerfälle liefern eine präzise, brain-lesbare Meldung: Datei fehlt,
/// kein UTF-8, Anker nicht gefunden (mit Zeilenenden-Toleranz CRLF↔LF),
/// Anker mehrdeutig (Trefferzahl).
pub fn apply_edit(path: &str, old: &str, new: &str) -> Result<String, String> {
    apply_edit_in_roots(&allowed_workspace_roots()?, path, old, new)
}

/// Variante mit explizitem Workspace-Root, unter anderem fuer isolierte Tests
/// und Aufrufer, die ihren Worktree nicht ueber den Prozess-CWD festlegen.
pub fn apply_edit_in(
    workspace_root: &Path,
    path: &str,
    old: &str,
    new: &str,
) -> Result<String, String> {
    let roots = vec![canonical_root(workspace_root)?];
    apply_edit_in_roots(&roots, path, old, new)
}

/// Wie [`apply_edit_in`], aber gegen eine Menge erlaubter Roots (Repo +
/// Worktrees). Das ist der Pfad, den der laufende Harness benutzt.
pub fn apply_edit_in_roots(
    roots: &[PathBuf],
    path: &str,
    old: &str,
    new: &str,
) -> Result<String, String> {
    let p = resolve_existing_any(roots, Path::new(path))
        .map_err(|e| format!("edit fehlgeschlagen: {e}"))?;
    if !p.is_file() {
        return Err(format!(
            "edit fehlgeschlagen: Datei nicht gefunden: {path}. Fuer neue Dateien die write-Action nutzen."
        ));
    }
    let content = fs::read_to_string(&p)
        .map_err(|e| format!("edit fehlgeschlagen: {path} nicht als UTF-8 lesbar: {e}"))?;

    // 1. Versuch: exakter Match.
    let (old_eff, new_eff, note) = match content.matches(old).count() {
        1 => (old.to_string(), new.to_string(), ""),
        0 => {
            // Zeilenenden-Toleranz: Brain schickt oft LF, Datei hat CRLF (oder
            // umgekehrt). Anker und Ersatz konsistent umkodieren und erneut zählen.
            let (alt_old, alt_new) = if old.contains("\r\n") {
                (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"))
            } else {
                (old.replace('\n', "\r\n"), new.replace('\n', "\r\n"))
            };
            let crlf_hit = if alt_old == old {
                0
            } else {
                content.matches(&alt_old).count()
            };
            match crlf_hit {
                1 => (
                    alt_old,
                    alt_new,
                    " (Zeilenenden-Toleranz CRLF/LF angewandt)",
                ),
                n if n > 1 => return Err(anchor_ambiguous(path, n)),
                // 0: letzter Fallback — whitespace-tolerantes Zeilen-Matching.
                // LLMs reproduzieren exakte Einrückung oft nicht; kimi hex-dumpte
                // am 2026-07-22 die Datei, um den Anker zu treffen. Wir matchen
                // Zeile für Zeile mit getrimmtem Whitespace, aber NUR wenn
                // eindeutig, und ersetzen den ECHTEN Datei-Span.
                _ => match whitespace_tolerant_span(&content, old) {
                    Ok((start, end)) => {
                        let line = content[..start].matches('\n').count() + 1;
                        let updated = format!(
                            "{}{}{}",
                            &content[..start],
                            new.trim_end_matches(['\r', '\n']),
                            &content[end..]
                        );
                        fs::write(&p, &updated).map_err(|e| {
                            format!("edit fehlgeschlagen: {path} nicht schreibbar: {e}")
                        })?;
                        return Ok(format!(
                            "edit ok: {path} — Ersetzung ab Zeile {line} (Whitespace-Toleranz angewandt). Datei jetzt {} Zeilen.",
                            updated.lines().count()
                        ));
                    }
                    Err(0) => return Err(anchor_not_found(path, &content, old)),
                    Err(n) => return Err(anchor_ambiguous(path, n)),
                },
            }
        }
        n => return Err(anchor_ambiguous(path, n)),
    };

    let idx = content.find(&old_eff).expect("Match wurde soeben gezaehlt");
    let line = content[..idx].matches('\n').count() + 1;
    let updated = content.replacen(&old_eff, &new_eff, 1);
    fs::write(&p, &updated)
        .map_err(|e| format!("edit fehlgeschlagen: {path} nicht schreibbar: {e}"))?;
    Ok(format!(
        "edit ok: {path} — Ersetzung ab Zeile {line}{note}. Datei jetzt {} Zeilen.",
        updated.lines().count()
    ))
}

/// Findet den Byte-Bereich `(start, end)` in `content`, an dem `old` Zeile für
/// Zeile matcht, wenn man führenden/nachlaufenden Whitespace je Zeile ignoriert.
///
/// Nur bei EINDEUTIGKEIT erfolgreich: `Err(0)` = kein Treffer, `Err(n>1)` =
/// mehrdeutig. `end` zeigt hinter das Inhaltsende der letzten Ankerzeile (ohne
/// deren Zeilenumbruch), damit die Ersetzung die Zeilenstruktur nicht zerstört.
pub(super) fn whitespace_tolerant_span(content: &str, old: &str) -> Result<(usize, usize), usize> {
    let old_lines: Vec<&str> = old.lines().map(str::trim).collect();
    if old_lines.is_empty() {
        return Err(0);
    }
    // Zeilen des Inhalts mit Byte-Grenzen: (start, content_end ohne \r\n, trimmed).
    let mut spans: Vec<(usize, usize, &str)> = Vec::new();
    let mut pos = 0usize;
    for raw in content.split_inclusive('\n') {
        let start = pos;
        pos += raw.len();
        let trimmed_end = raw.trim_end_matches(['\r', '\n']);
        spans.push((start, start + trimmed_end.len(), trimmed_end.trim()));
    }
    let k = old_lines.len();
    if k > spans.len() {
        return Err(0);
    }
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for i in 0..=spans.len() - k {
        if (0..k).all(|j| spans[i + j].2 == old_lines[j]) {
            hits.push((spans[i].0, spans[i + k - 1].1));
        }
    }
    match hits.len() {
        1 => Ok(hits[0]),
        n => Err(n),
    }
}

/// Anker nicht gefunden — MIT dem tatsaechlichen Dateiinhalt an der
/// wahrscheinlichsten Stelle.
///
/// # Warum der Ist-Stand mit hinein muss
///
/// Die alte Meldung riet, den Stand „z.B. mit Select-String" zu pruefen. Das
/// kostet einen kompletten weiteren Turn — und ein Turn kostet hier real 30 bis
/// 135 Sekunden (gemessen am 06.08.2026 ueber die Zeitstempel eines Laufs, der
/// nach 900s in den wall_timeout lief; 889 dieser 900 Sekunden waren
/// Brain-Antwortzeiten). Im selben Lauf scheiterten ZWEI Edits nacheinander an
/// ihren Ankern.
///
/// Wer dem Brain zeigt, was an der erwarteten Stelle wirklich steht, spart den
/// Leseturn und macht den zweiten Versuch treffsicher. Das ist kein Komfort,
/// das sind zwei Minuten Budget pro Fehlschlag.
fn anchor_not_found(path: &str, content: &str, old: &str) -> String {
    let hinweis = match nearest_context(content, old) {
        Some((line, block)) => format!("\nSo steht es dort wirklich (ab Zeile {line}):\n{block}"),
        None => String::new(),
    };
    format!(
        "edit fehlgeschlagen: old_string in {path} nicht gefunden. Kopiere den Anker \
         EXAKT aus der Datei (inkl. Einrueckung).{hinweis}"
    )
}

/// Sucht die Stelle, die dem Anker am naechsten kommt, und liefert
/// `(Startzeile, Ausschnitt mit Zeilennummern)`.
///
/// Gesucht wird ueber die erste nicht-leere Zeile des Ankers, mit getrimmtem
/// Whitespace — das ist genau die Zeile, die ein Brain am ehesten richtig
/// erinnert, waehrend Einrueckung und Folgezeilen abweichen.
fn nearest_context(content: &str, old: &str) -> Option<(usize, String)> {
    const UMGEBUNG: usize = 3;
    let anker = old.lines().map(str::trim).find(|l| !l.is_empty())?;
    if anker.len() < 4 {
        // Zu kurz, um damit sinnvoll zu suchen — sonst zeigen wir eine
        // beliebige Stelle und fuehren in die Irre.
        return None;
    }
    let zeilen: Vec<&str> = content.lines().collect();
    let treffer = zeilen
        .iter()
        .position(|l| l.trim() == anker)
        .or_else(|| zeilen.iter().position(|l| l.trim().contains(anker)))
        .or_else(|| {
            // Letzter Versuch: die Zeile, die den laengsten gemeinsamen Anfang hat.
            zeilen
                .iter()
                .enumerate()
                .map(|(i, l)| (i, gemeinsamer_anfang(l.trim(), anker)))
                .filter(|(_, n)| *n >= 8)
                .max_by_key(|(_, n)| *n)
                .map(|(i, _)| i)
        })?;
    let von = treffer.saturating_sub(UMGEBUNG);
    let bis = (treffer + UMGEBUNG + 1).min(zeilen.len());
    let block = zeilen[von..bis]
        .iter()
        .enumerate()
        .map(|(k, l)| format!("{:>5} | {l}", von + k + 1))
        .collect::<Vec<_>>()
        .join("\n");
    Some((von + 1, block))
}

fn gemeinsamer_anfang(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn anchor_ambiguous(path: &str, count: usize) -> String {
    format!(
        "edit fehlgeschlagen: old_string ist in {path} mehrdeutig ({count} Treffer). \
         Erweitere den Anker um umliegende Zeilen, bis er eindeutig ist."
    )
}

/// Schreibt eine NEUE Datei. Existiert `path` bereits, schlägt die Aktion fehl
/// (Änderungen an Bestandsdateien laufen über `edit` — kein stilles Überschreiben).
pub fn apply_write(path: &str, content: &str) -> Result<String, String> {
    apply_write_in_roots(&allowed_workspace_roots()?, path, content)
}

/// Variante mit explizitem Workspace-Root. Neue Elternverzeichnisse werden erst
/// nach erfolgreicher Escape-/Symlink-Pruefung angelegt.
pub fn apply_write_in(workspace_root: &Path, path: &str, content: &str) -> Result<String, String> {
    let roots = vec![canonical_root(workspace_root)?];
    apply_write_in_roots(&roots, path, content)
}

/// Wie [`apply_write_in`], aber gegen eine Menge erlaubter Roots (Repo +
/// Worktrees). Das ist der Pfad, den der laufende Harness benutzt.
pub fn apply_write_in_roots(
    roots: &[PathBuf],
    path: &str,
    content: &str,
) -> Result<String, String> {
    let p = resolve_new_any(roots, Path::new(path))
        .map_err(|e| format!("write fehlgeschlagen: {e}"))?;
    let safe_target = if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "write fehlgeschlagen: Verzeichnis {} nicht anlegbar: {e}",
                    parent.display()
                )
            })?;
            // Nach dem Anlegen erneut kanonisieren: ein schon vorhandener
            // Symlink-Elternpfad darf auch in diesem Fenster nicht entkommen.
            let canonical_parent = parent.canonicalize().map_err(|e| {
                format!(
                    "write fehlgeschlagen: Elternpfad {} nicht kanonisierbar: {e}",
                    parent.display()
                )
            })?;
            ensure_inside_any(roots, &canonical_parent, Path::new(path))
                .map_err(|e| format!("write fehlgeschlagen: {e}"))?;
            let file_name = p
                .file_name()
                .ok_or_else(|| format!("write fehlgeschlagen: ungueltiger Dateiname: {path}"))?;
            canonical_parent.join(file_name)
        } else {
            p.clone()
        }
    } else {
        p.clone()
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&safe_target)
        .map_err(|e| format!("write fehlgeschlagen: {path} nicht schreibbar: {e}"))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("write fehlgeschlagen: {path} nicht schreibbar: {e}"))?;
    Ok(format!(
        "write ok: {path} erstellt ({} Bytes, {} Zeilen).",
        content.len(),
        content.lines().count()
    ))
}

/// Kompakter Dateibaum des Arbeitsverzeichnisses für den Initial-Prompt
/// (Repo-Kontext, Phase 2). Bewusst begrenzt: max. Tiefe 3, max. `max_entries`
/// Zeilen, Build-/VCS-/Profil-Verzeichnisse übersprungen.
pub fn worktree_context(max_entries: usize) -> String {
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    worktree_context_in(&cwd, max_entries)
}

/// Variante von [`worktree_context`] fuer Controller mit explizit gebundenem
/// Workspace (z.B. Benchmark-Worktrees).
pub fn worktree_context_in(workspace_root: &Path, max_entries: usize) -> String {
    // Kill-Switch, z.B. für Worker in riesigen Arbeitsverzeichnissen.
    if std::env::var("WEBAGENT_NO_TREE")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        return String::new();
    }
    let mut lines: Vec<String> = Vec::new();
    collect_tree(workspace_root, "", 0, 3, max_entries, &mut lines);
    if lines.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "Arbeitsverzeichnis: {}\nDateibaum (begrenzt, Tiefe<=3):\n",
        workspace_root.display()
    );
    let truncated = lines.len() >= max_entries;
    out.push_str(&lines.join("\n"));
    if truncated {
        out.push_str("\n… (gekuerzt)");
    }
    out
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "venv",
    ".venv",
    "__pycache__",
    "profiles",
    "runtime-workers",
    "_archive",
];

fn collect_tree(
    dir: &Path,
    prefix: &str,
    depth: usize,
    max_depth: usize,
    max_entries: usize,
    out: &mut Vec<String>,
) {
    if depth >= max_depth || out.len() >= max_entries {
        return;
    }
    let mut entries: Vec<_> = match fs::read_dir(dir) {
        Ok(rd) => rd.flatten().collect(),
        Err(_) => return,
    };
    entries.sort_by_key(|e| (e.path().is_file(), e.file_name()));
    for entry in entries {
        if out.len() >= max_entries {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            out.push(format!("{prefix}{name}/"));
            collect_tree(
                &path,
                &format!("{prefix}  "),
                depth + 1,
                max_depth,
                max_entries,
                out,
            );
        } else {
            out.push(format!("{prefix}{name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::EditOperation;
    use std::path::PathBuf;

    /// Ein gescheiterter Anker muss den IST-Stand mitliefern.
    ///
    /// Gemessen am 06.08.2026: ein Brain-Turn kostet 30 bis 135 Sekunden. Die
    /// alte Meldung riet, den Stand selbst nachzulesen — das ist ein ganzer
    /// Turn. Im selben Lauf scheiterten zwei Edits nacheinander an ihren
    /// Ankern, danach lief er in den 900s-wall_timeout.
    #[test]
    fn gescheiterter_anker_zeigt_was_wirklich_dasteht() {
        let inhalt = "fn eins() {}\n\nfn contains_chaining(cmd: &str) -> bool {\n    let mut state = State::Normal;\n    true\n}\n";
        // Das Brain erinnert die Signatur falsch (anderer Parametername).
        let meldung = anchor_not_found(
            "src/shell_policy.rs",
            inhalt,
            "fn contains_chaining(command: &str) -> bool {",
        );
        assert!(meldung.contains("nicht gefunden"));
        assert!(
            meldung.contains("So steht es dort wirklich"),
            "Ist-Stand fehlt: {meldung}"
        );
        assert!(
            meldung.contains("fn contains_chaining(cmd: &str)"),
            "die echte Zeile muss drinstehen: {meldung}"
        );
        assert!(
            meldung.contains("    3 |"),
            "Zeilennummern muessen mit: {meldung}"
        );
    }

    #[test]
    fn zu_kurzer_anker_zeigt_lieber_nichts() {
        // Bei einem Zweizeichen-Anker waere jede Fundstelle Zufall — dann in
        // die Irre zu fuehren ist schlechter als zu schweigen.
        let meldung = anchor_not_found("a.rs", "fn eins() {}\nfn zwei() {}\n", "{}");
        assert!(!meldung.contains("So steht es dort wirklich"), "{meldung}");
    }

    #[test]
    fn kontext_findet_auch_bei_abweichender_einrueckung() {
        let inhalt = "mod a {\n        let wert = berechne(x);\n}\n";
        let (zeile, block) = nearest_context(inhalt, "let wert = berechne(x);").unwrap();
        assert_eq!(zeile, 1);
        assert!(block.contains("let wert = berechne(x);"), "{block}");
    }

    fn test_root() -> PathBuf {
        let dir = std::env::temp_dir().join("webagent_file_actions_tests");
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    /// Entfernt einen stehengebliebenen Testlaufrest, bevor derselbe Pfad erneut
    /// verwendet wird. Das schÃ¼tzt gegen Windows-PID-Wiederverwendung zwischen
    /// zwei Testprozessen; innerhalb eines Prozesses bleibt der ZÃ¤hler eindeutig.
    fn reset_test_root(dir: &Path) -> PathBuf {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir).unwrap();
        dir.to_path_buf()
    }

    fn unique_test_root(label: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = test_root().join(format!("{}_{}_{}", label, std::process::id(), sequence));
        reset_test_root(&dir)
    }

    fn temp_file(name: &str, content: &str) -> PathBuf {
        let dir = test_root();
        let p = dir.join(format!("{}_{}", std::process::id(), name));
        let _ = fs::remove_file(&p);
        fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn reset_test_root_entfernt_vorlaufreste() {
        let dir = test_root().join(format!("stale_root_{}", std::process::id()));
        let parent = dir.parent().unwrap().to_path_buf();
        let cleaned = reset_test_root(&dir);
        let stale = cleaned.join("sub").join("stale.txt");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, "alt").unwrap();

        let cleaned = reset_test_root(&dir);
        assert_eq!(cleaned, dir);
        assert!(cleaned.is_dir());
        assert!(
            parent.is_dir(),
            "Gemeinsame Testwurzel darf bestehen bleiben"
        );
        assert!(
            !stale.exists(),
            "Vorlaufrest muss vor Wiederverwendung weg sein"
        );
    }

    #[test]
    fn edit_replaces_unique_anchor() {
        let p = temp_file("unique.txt", "alpha\nbeta\ngamma\n");
        let msg = apply_edit_in(&test_root(), p.to_str().unwrap(), "beta", "BETA").unwrap();
        assert!(msg.contains("edit ok"), "{msg}");
        assert!(msg.contains("Zeile 2"), "{msg}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "alpha\nBETA\ngamma\n");
    }

    #[test]
    fn edit_batch_aendert_mehrere_hunks_und_dateien() {
        let root = test_root().join(format!("batch_ok_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "eins\nzwei\ndrei\n").unwrap();
        fs::write(root.join("b.txt"), "alpha\nbeta\n").unwrap();
        let edits = vec![
            EditOperation {
                path: "a.txt".into(),
                old_string: "eins".into(),
                new_string: "EINS".into(),
            },
            EditOperation {
                path: "a.txt".into(),
                old_string: "drei".into(),
                new_string: "DREI".into(),
            },
            EditOperation {
                path: "b.txt".into(),
                old_string: "beta".into(),
                new_string: "BETA".into(),
            },
        ];
        let message = apply_edit_batch_in(&root, &edits).unwrap();
        assert!(message.contains("3 Ersetzungen in 2 Datei"), "{message}");
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap(),
            "EINS\nzwei\nDREI\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("b.txt")).unwrap(),
            "alpha\nBETA\n"
        );
    }

    #[test]
    fn edit_batch_validiert_komplett_bevor_es_schreibt() {
        let root = test_root().join(format!("batch_rollback_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "original a\n").unwrap();
        fs::write(root.join("b.txt"), "original b\n").unwrap();
        let edits = vec![
            EditOperation {
                path: "a.txt".into(),
                old_string: "original a".into(),
                new_string: "geaendert".into(),
            },
            EditOperation {
                path: "b.txt".into(),
                old_string: "nicht vorhanden".into(),
                new_string: "x".into(),
            },
        ];
        assert!(apply_edit_batch_in(&root, &edits).is_err());
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap(),
            "original a\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("b.txt")).unwrap(),
            "original b\n"
        );
    }

    #[test]
    fn edit_batch_rescues_unique_anchor_without_indentation() {
        let root = test_root().join(format!("batch_whitespace_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("pool.rs"),
            "enum Command {\n    Query {\n        fresh: bool,\n    },\n}\n",
        )
        .unwrap();
        let edits = vec![crate::protocol::EditOperation {
            path: "pool.rs".to_string(),
            old_string: "enum Command {\nQuery {\nfresh: bool,\n},\n}".to_string(),
            new_string:
                "enum Mode { Fresh, Continue }\n\nenum Command {\nQuery {\nmode: Mode,\n},\n}"
                    .to_string(),
        }];

        apply_edit_batch_in(&root, &edits).unwrap();
        let updated = fs::read_to_string(root.join("pool.rs")).unwrap();
        assert!(updated.contains("enum Mode { Fresh, Continue }"));
        assert!(!updated.contains("fresh: bool"));
    }

    #[test]
    fn edit_batch_rejects_ambiguous_whitespace_fallback() {
        let root = test_root().join(format!("batch_ambiguous_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("x.rs"), "    value\nvalue\n").unwrap();
        let edits = vec![crate::protocol::EditOperation {
            path: "x.rs".to_string(),
            old_string: "value".to_string(),
            new_string: "changed".to_string(),
        }];

        let error = apply_edit_batch_in(&root, &edits).unwrap_err();
        assert!(error.contains("mehrdeutig"));
        assert_eq!(
            fs::read_to_string(root.join("x.rs")).unwrap(),
            "    value\nvalue\n"
        );
    }

    #[test]
    fn edit_batch_verweigert_workspace_escape() {
        let root = test_root().join(format!("batch_escape_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        // `..` ist erlaubt, solange das aufgeloeste Ziel im Root liegt. Hier
        // liegt es ausserhalb: Parent-Datei anlegen, damit der Test wirklich die
        // Containment-Pruefung trifft (und nicht nur "Datei nicht gefunden").
        let outside = root.parent().unwrap().join("outside.txt");
        fs::write(&outside, "a").unwrap();
        let edits = vec![EditOperation {
            path: "../outside.txt".into(),
            old_string: "a".into(),
            new_string: "b".into(),
        }];
        let err = apply_edit_batch_in(&root, &edits).unwrap_err();
        assert!(err.contains("ausserhalb"), "{err}");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "a");
    }

    #[test]
    fn edit_rejects_missing_anchor() {
        let p = temp_file("missing.txt", "alpha\n");
        let err = apply_edit_in(&test_root(), p.to_str().unwrap(), "nicht-da", "x").unwrap_err();
        assert!(err.contains("nicht gefunden"), "{err}");
    }

    #[test]
    fn edit_rejects_ambiguous_anchor() {
        let p = temp_file("ambig.txt", "dup\ndup\n");
        let err = apply_edit_in(&test_root(), p.to_str().unwrap(), "dup", "x").unwrap_err();
        assert!(err.contains("mehrdeutig (2 Treffer)"), "{err}");
    }

    #[test]
    fn edit_tolerates_crlf_file_with_lf_anchor() {
        let p = temp_file("crlf.txt", "eins\r\nzwei\r\ndrei\r\n");
        let msg = apply_edit_in(
            &test_root(),
            p.to_str().unwrap(),
            "zwei\ndrei",
            "zwei\nDREI",
        )
        .unwrap();
        assert!(msg.contains("Zeilenenden-Toleranz"), "{msg}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "eins\r\nzwei\r\nDREI\r\n");
    }

    #[test]
    fn edit_missing_file_points_to_write() {
        let err = apply_edit_in(&test_root(), "Z:/gibts/nicht.txt", "a", "b").unwrap_err();
        assert!(err.contains("write-Action"), "{err}");
    }

    #[test]
    fn edit_empty_new_deletes_anchor() {
        let p = temp_file("delete.txt", "bleibt-WEG-bleibt");
        apply_edit_in(&test_root(), p.to_str().unwrap(), "-WEG-", "").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "bleibtbleibt");
    }

    #[test]
    fn edit_handles_umlauts() {
        // Dogfood-Fund (zai, Testfall 3): UTF-8-korrekte Suche mit Umlauten.
        let p = temp_file("umlaut.txt", "Grüße aus Köln\nTschüß\n");
        apply_edit_in(&test_root(), p.to_str().unwrap(), "Köln", "Düsseldorf").unwrap();
        assert_eq!(
            fs::read_to_string(&p).unwrap(),
            "Grüße aus Düsseldorf\nTschüß\n"
        );
    }

    #[test]
    fn edit_at_file_start_and_end() {
        // Dogfood-Fund (zai, Testfall 8): Anker in erster/letzter Zeile.
        let p = temp_file("bounds.txt", "erste\nmitte\nletzte");
        apply_edit_in(&test_root(), p.to_str().unwrap(), "erste", "ERSTE").unwrap();
        apply_edit_in(&test_root(), p.to_str().unwrap(), "letzte", "LETZTE").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "ERSTE\nmitte\nLETZTE");
    }

    #[test]
    fn write_creates_new_file_with_parents() {
        let dir = test_root();
        let p = dir.join(format!("{}_sub/neu.txt", std::process::id()));
        let _ = fs::remove_file(&p);
        let msg = apply_write_in(&test_root(), p.to_str().unwrap(), "inhalt\n").unwrap();
        assert!(msg.contains("write ok"), "{msg}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "inhalt\n");
    }

    #[test]
    fn write_refuses_existing_file() {
        let p = temp_file("existiert.txt", "alt");
        let err = apply_write_in(&test_root(), p.to_str().unwrap(), "neu").unwrap_err();
        assert!(err.contains("existiert bereits"), "{err}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "alt");
    }

    #[test]
    fn file_actions_allow_parent_traversal_inside_root() {
        // Bis 2026-12-13 wurde `..` syntaktisch verboten. Der Coder wich
        // daraufhin auf `bash` aus (ungeprueft) und hinterliess tmp_*.rs im
        // Repo. Die Grenze ist das aufgeloeste Ziel, nicht die Schreibweise.
        let root = unique_test_root("traversal_root");
        fs::create_dir_all(root.join("sub")).unwrap();
        let existing = root.join("target.txt");
        fs::write(&existing, "alt").unwrap();

        apply_edit_in(&root, "sub/../target.txt", "alt", "neu").unwrap();
        assert_eq!(fs::read_to_string(&existing).unwrap(), "neu");

        apply_write_in(&root, "sub/../neu.txt", "neu").unwrap();
        assert_eq!(fs::read_to_string(root.join("neu.txt")).unwrap(), "neu");
    }

    #[test]
    fn file_actions_reject_parent_traversal_that_escapes_root() {
        let base = unique_test_root("traversal_escape");
        let root = base.join("root");
        fs::create_dir_all(root.join("sub")).unwrap();
        let outside = base.join("outside.txt");
        fs::write(&outside, "alt").unwrap();

        let err = apply_edit_in(&root, "sub/../../outside.txt", "alt", "neu").unwrap_err();
        assert!(err.contains("ausserhalb"), "{err}");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "alt");
    }

    #[test]
    fn file_actions_allow_second_root_but_not_foreign_dir() {
        // Der reale Fall: Haupt-Repo als Root 1, Coder-Worktree als Root 2.
        let base = unique_test_root("multi_root");
        let repo = base.join("repo");
        let worktree = base.join("worktree");
        fs::create_dir_all(repo.join("crates")).unwrap();
        fs::create_dir_all(worktree.join("crates")).unwrap();
        let roots = vec![
            repo.canonicalize().unwrap(),
            worktree.canonicalize().unwrap(),
        ];

        // Relativer Pfad bleibt im Primaer-Root.
        apply_write_in_roots(&roots, "crates/a.txt", "eins").unwrap();
        assert!(repo.join("crates/a.txt").is_file());

        // Absoluter Pfad in den Worktree ist erlaubt (write + read + edit).
        let target = worktree.join("crates").join("b.txt");
        apply_write_in_roots(&roots, target.to_str().unwrap(), "zwei").unwrap();
        assert_eq!(
            read_text_in_roots(&roots, target.to_str().unwrap()).unwrap(),
            "zwei"
        );
        apply_edit_in_roots(&roots, target.to_str().unwrap(), "zwei", "drei").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "drei");

        // Fremdes Verzeichnis bleibt verboten.
        let outside = base.join("outside.txt");
        fs::write(&outside, "alt").unwrap();
        let err =
            apply_edit_in_roots(&roots, outside.to_str().unwrap(), "alt", "neu").unwrap_err();
        assert!(err.contains("ausserhalb"), "{err}");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "alt");
    }

    #[test]
    fn file_actions_reject_absolute_path_outside_root() {
        let base = test_root().join(format!("{}_absolute_escape", std::process::id()));
        let root = base.join("root");
        let outside = base.join("outside.txt");
        fs::create_dir_all(&root).unwrap();
        fs::write(&outside, "alt").unwrap();

        let edit = apply_edit_in(&root, outside.to_str().unwrap(), "alt", "neu").unwrap_err();
        assert!(edit.contains("ausserhalb"), "{edit}");
        let new_outside = base.join("new-outside.txt");
        let write = apply_write_in(&root, new_outside.to_str().unwrap(), "neu").unwrap_err();
        assert!(write.contains("ausserhalb"), "{write}");
        assert_eq!(fs::read_to_string(outside).unwrap(), "alt");
        assert!(!new_outside.exists());
    }

    #[test]
    fn file_actions_allow_absolute_path_inside_root() {
        let root = unique_test_root("absolute_inside");
        fs::create_dir_all(&root).unwrap();
        let existing = root.join("existing.txt");
        fs::write(&existing, "alt").unwrap();
        apply_edit_in(&root, existing.to_str().unwrap(), "alt", "neu").unwrap();

        let new_file = root.join("sub").join("new.txt");
        apply_write_in(&root, new_file.to_str().unwrap(), "inhalt").unwrap();
        assert_eq!(fs::read_to_string(existing).unwrap(), "neu");
        assert_eq!(fs::read_to_string(new_file).unwrap(), "inhalt");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn file_actions_reject_symlink_escape() {
        let base = test_root().join(format!("{}_symlink_escape", std::process::id()));
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let outside_file = outside.join("existing.txt");
        fs::write(&outside_file, "alt").unwrap();
        let link = root.join("escape");

        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&outside, &link);
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&outside, &link);
        // Windows kann Symlink-Erstellung ohne Developer Mode/Privileg ablehnen.
        if linked.is_err() {
            return;
        }

        let escaped_existing = link.join("existing.txt");
        let edit =
            apply_edit_in(&root, escaped_existing.to_str().unwrap(), "alt", "neu").unwrap_err();
        assert!(edit.contains("ausserhalb"), "{edit}");

        let escaped_new = link.join("new.txt");
        let write = apply_write_in(&root, escaped_new.to_str().unwrap(), "neu").unwrap_err();
        assert!(write.contains("ausserhalb"), "{write}");
        assert_eq!(fs::read_to_string(outside_file).unwrap(), "alt");
        assert!(!outside.join("new.txt").exists());
    }

    #[test]
    fn worktree_context_is_bounded() {
        let ctx = worktree_context(10);
        // Im Repo-Root aufgerufen: nicht leer, nie mehr als max_entries+Kopf.
        if !ctx.is_empty() {
            assert!(ctx.lines().count() <= 13, "{ctx}");
        }
    }

    #[test]
    fn whitespace_tolerant_match_rescues_wrong_indentation() {
        // kimis reales Problem (2026-07-22): richtiger Code, falsche Einrueckung.
        let dir = std::env::temp_dir().join(format!("wsedit_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t1.rs");
        std::fs::write(
            &f,
            "fn a() {
        let x = 1;
        return x;
}
",
        )
        .unwrap();
        let r = apply_edit_in(
            &dir,
            f.to_str().unwrap(),
            "    let x = 1;
    return x;",
            "    let x = 42;
    return x;",
        );
        assert!(r.is_ok(), "sollte per Whitespace-Toleranz greifen: {r:?}");
        assert!(r.unwrap().contains("Whitespace-Toleranz"));
        let after = std::fs::read_to_string(&f).unwrap();
        assert!(
            after.contains("let x = 42;"),
            "Ersetzung angewandt: {after:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whitespace_tolerant_match_refuses_when_ambiguous() {
        let dir = std::env::temp_dir().join(format!("wsedit2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t2.rs");
        std::fs::write(
            &f,
            "  let x = 1;
    let x = 1;
",
        )
        .unwrap();
        let r = apply_edit_in(&dir, f.to_str().unwrap(), "let x = 1;", "let x = 2;");
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("mehrdeutig"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whitespace_tolerant_match_still_fails_when_truly_absent() {
        let dir = std::env::temp_dir().join(format!("wsedit3_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t3.rs");
        std::fs::write(
            &f,
            "fn a() {}
",
        )
        .unwrap();
        let r = apply_edit_in(&dir, f.to_str().unwrap(), "let y = nonexistent;", "x");
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("nicht gefunden"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn span_finder_is_unit_checkable() {
        let content = "aaa
    ziel eins
    ziel zwei
bbb
";
        let (start, end) = whitespace_tolerant_span(
            content,
            "ziel eins
ziel zwei",
        )
        .unwrap();
        assert_eq!(
            &content[start..end],
            "    ziel eins
    ziel zwei"
        );
        assert_eq!(whitespace_tolerant_span(content, "gibts nicht"), Err(0));
    }
}
