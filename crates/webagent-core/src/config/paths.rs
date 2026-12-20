use std::cell::RefCell;
use std::env;
use std::path::{Path, PathBuf};

thread_local! {
    /// Pro-Thread-Override fuer Tests; nur `with_test_data_dir` setzt sie.
    static TEST_DATA_DIR_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Führt `f` mit einem pro-Thread-Datenordner aus und stellt den alten Wert wieder her.
///
/// Damit kann ein Test sein Registry/email_order vollständig isolieren, ohne
/// den globalen `webagent_test_data` mit parallelen Tests zu teilen.
#[allow(dead_code)] // test-only Helper; im Lib-Target ohne `--test` nicht erreichbar
pub fn with_test_data_dir<R>(dir: PathBuf, f: impl FnOnce() -> R) -> R {
    TEST_DATA_DIR_OVERRIDE.with(|cell| {
        let prev = cell.replace(Some(dir));
        let out = f();
        cell.replace(prev);
        out
    })
}

/// Root-Verzeichnis der WebAgent-Installation (Elternverzeichnis von src/).
/// Compile-Zeit-Pfad — nur als Legacy-Quelle der Migration und für
/// Entwicklungs-Prompts. Nutzerdaten (Profile/Data) hängen NICHT daran,
/// siehe `webagent_root_stable`.
///
/// T-1011: `config` moved into the `webagent-core` member. Two levels above
/// that crate's manifest is the workspace root, which keeps the pre-extraction
/// path semantics for callers in the root crate. Bundled selector assets are
/// crate-local and have their own path in `config::selectors_dir()`.
pub fn root_dir() -> PathBuf {
    let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Prompt building canonicalizes the workspace root; make the helper agree
    // so `build_task_prompt()` and its callers see the same string.
    candidate.canonicalize().unwrap_or(candidate)
}

/// Stabiler, install-/release-unabhängiger Basisort für nutzergeschriebene
/// Daten (Profile + data). Überlebt ein In-Place-Update, weil er NICHT am
/// Build-/Deploy-Pfad (CARGO_MANIFEST_DIR) hängt.
///
/// Auflösung (Priorität): WEBAGENT_ROOT (env) → install_webagent_root.txt
/// (Marker neben der Executable) → %LOCALAPPDATA%\webagent (Windows) bzw.
/// ~/webagent (Fallback) → CARGO_MANIFEST_DIR/webagent (allerletzter
/// Dev-/Debug-Fallback).
pub fn webagent_root_stable() -> PathBuf {
    if let Ok(d) = env::var("WEBAGENT_ROOT") {
        let s = d.trim();
        if !s.is_empty() {
            return PathBuf::from(s);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let marker = dir.join("install_webagent_root.txt");
            if let Ok(c) = std::fs::read_to_string(&marker) {
                let s = c.trim();
                if !s.is_empty() {
                    return PathBuf::from(s);
                }
            }
        }
    }
    if let Ok(v) = env::var("LOCALAPPDATA") {
        let s = v.trim();
        if !s.is_empty() {
            return PathBuf::from(s).join("webagent");
        }
    }
    if let Ok(v) = env::var("USERPROFILE") {
        let s = v.trim();
        if !s.is_empty() {
            return PathBuf::from(s).join("webagent");
        }
    }
    if let Some(home) = dirs_home() {
        return home.join("webagent");
    }
    root_dir().join("webagent")
}

/// ~/webagent ohne externes Crate (rein-Rust-Regel): nur via HOME-env.
fn dirs_home() -> Option<PathBuf> {
    env::var("HOME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Lokaler, garantiert nicht geteilter Root — die untere Haelfte von
/// [`webagent_root_stable`] (LOCALAPPDATA/USERPROFILE-Fallbacks). Wird genutzt,
/// wenn der echte Root auf einem UNC-Pfad (SMB-Share) liegt: Laufzeit-Leases
/// duerfen dann nicht auf dem Share landen, sondern wandern hierher
/// (profiluebergreifende Kollisionen zwischen zwei PCs, siehe
/// `swarm_base_dir_for`).
pub fn local_root_stable() -> PathBuf {
    if let Ok(v) = env::var("LOCALAPPDATA") {
        let s = v.trim();
        if !s.is_empty() {
            return PathBuf::from(s).join("webagent");
        }
    }
    if let Ok(v) = env::var("USERPROFILE") {
        let s = v.trim();
        if !s.is_empty() {
            return PathBuf::from(s).join("webagent");
        }
    }
    if let Some(home) = dirs_home() {
        return home.join("webagent");
    }
    root_dir().join("webagent")
}

/// UNC-Pfad (\pc\share\...) erkennen — rein ueber den Pfadstring, ohne
/// Windows-API/neue Dependencies (rein-Rust-Regel).
pub fn is_unc_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with("\\\\") || s.starts_with("//")
}

/// Zugewiesenes Netzlaufwerk (SMB-Share hinter einem Laufwerksbuchstaben)
/// erkennen — Windows via GetDriveTypeW(DRIVE_REMOTE); das Storage-Feature ist
/// bereits in webagent-core aktiv, keine neue Dependency.
#[cfg(windows)]
fn drive_letter_is_remote(p: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    /// Win32-Konstante (4) — in windows-sys 0.59 nicht als Konstante
    /// exportiert, daher lokal definiert.
    const DRIVE_REMOTE: u32 = 4;
    let Some(std::path::Component::Prefix(prefix)) = p.components().next() else {
        return false;
    };
    if !matches!(prefix.kind(), std::path::Prefix::Disk(_)) {
        return false;
    }
    let root = format!("{}\\", prefix.as_os_str().to_string_lossy());
    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_REMOTE }
}

#[cfg(not(windows))]
fn drive_letter_is_remote(_p: &Path) -> bool {
    false
}

/// Liegt `p` auf einem geteilten/remote Pfad (UNC oder Netzlaufwerk)?
pub fn path_is_remote(p: &Path) -> bool {
    is_unc_path(p) || drive_letter_is_remote(p)
}

/// Hostname dieser Maschine (COMPUTERNAME bzw. HOSTNAME), sanitized auf
/// [a-z0-9._-], max. 64 Zeichen — Kennung fuer host-scoped Lease-Marker, wenn
/// profiles/ ueber SMB geteilt ist.
pub fn current_host() -> String {
    let raw = env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env::var("HOSTNAME").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "unknown".to_string());
    let mut host: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    host.truncate(64);
    if host.is_empty() {
        host = "unknown".to_string();
    }
    host
}

/// Basis-Verzeichnis fuer Swarm-Laufzeit-Leases. Liegt `base` auf einem
/// geteilten/remote Pfad (UNC oder Netzlaufwerk, z.B. weil `WEBAGENT_ROOT`
/// in eine SMB-Freigabe zeigt), duerfen Leases NICHT dort landen: zwei PCs
/// wuerden sonst auf demselben Netzwerkpfad kollidieren ("refusing cleanup of
/// profile owned by ..."). Laufzeit-Kopien wandern dann in den
/// machine-lokalen Root; Referenz-Profile bleiben shared/read-only. Bei
/// lokalem `base` bleibt alles unveraendert.
pub fn swarm_base_dir_for(base: &Path) -> PathBuf {
    if path_is_remote(base) {
        local_root_stable().join("profiles")
    } else {
        base.to_path_buf()
    }
}

/// src/-Verzeichnis
pub fn src_dir() -> PathBuf {
    root_dir().join("src")
}

/// data/-Verzeichnis für Runs, Memory, etc. (stabiler Ort).
///
/// Unter `cargo test` wird bewusst ein eigener Ort benutzt. Sonst schreiben
/// Testläufe in dieselben Dateien wie der Betrieb: im Score-Log standen real
/// Einträge mit `brain_id: "a"` und `"b"` neben den echten Brains und
/// verfälschten das Leaderboard. Ein Test, der Produktivdaten verändert, ist
/// kein Test mehr, sondern ein Nebeneffekt.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = TEST_DATA_DIR_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return dir;
    }
    if is_test_run() {
        return env::temp_dir().join("webagent_test_data");
    }
    webagent_root_stable().join("data")
}

/// Läuft der Prozess unter `cargo test`?
///
/// Cargo setzt beim Testlauf keine eindeutige Variable. Früher wurde nur
/// geprüft, ob die Binary unter `target/…/deps/` liegt. Auf dieser Werkbank
/// legt Cargo die Testbinaries jedoch unter
/// `target/debug/build/<crate>/<hash>/out/<target>-<16 Hex>.exe` ab — die
/// Annahme war also falsch, und Tests schrieben in
/// `%LOCALAPPDATA%\webagent\data` (echtes Leaderboard und Circuit-Breaker).
/// Der erste Fix erkannte nur `webagent-<16 Hex>.exe`; damit blieben die
/// Testbinaries der Untercrates (`webagent_api-…`, `webagent_core-…`,
/// `arch_layers-…`) unerkannt. Entscheidend ist der 16-Hex-Suffix, nicht der
/// Crate-Name davor. `cfg!(test)` deckt zusätzlich die Unit-Tests der eigenen
/// Crates ab. Wer es überstimmen muss, setzt `WEBAGENT_FORCE_REAL_DATA=1`.
/// Oeffentliche Variante fuer Session-Log (Tests sollen Produktiv-Logs nicht fuellen).
pub fn is_test_run_public() -> bool {
    is_test_run()
}

pub(crate) fn is_test_run() -> bool {
    if env::var("WEBAGENT_FORCE_REAL_DATA")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        return false;
    }
    if cfg!(test) {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if is_cargo_test_binary_name(name) {
        return true;
    }
    exe.parent()
        .and_then(|d| d.file_name())
        .map(|n| n == "deps")
        .unwrap_or(false)
}

/// Erkennt Cargo-Testbinaries am unverwechselbaren `<name>-<16 Hex>`-Suffix.
/// Der Präfix ist bewusst egal: je nach Crate heißt die Datei
/// `webagent-…`, `webagent_api-…`, `webagent_core-…` oder `arch_layers-…`.
/// Die produktive `webagent.exe` hat keinen Hex-Suffix und bleibt erkannt
/// als Nicht-Testlauf.
fn is_cargo_test_binary_name(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    let Some((_, hash)) = stem.rsplit_once('-') else {
        return false;
    };
    hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit())
}

/// data/runs/ — Run-Metadaten und Transcripts
pub fn runs_dir() -> PathBuf {
    data_dir().join("runs")
}

/// data/logs/ — Worker- und Session-Logs
pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// data/logs/sessions/ — minatioese Prozess-Session-Logs (.log + .jsonl)
pub fn sessions_dir() -> PathBuf {
    logs_dir().join("sessions")
}

/// data/memory/ — MemoryStore-Datenbank
pub fn memory_dir() -> PathBuf {
    data_dir().join("memory")
}

/// profiles/ — Browser-Profile (shared + brain-spezifisch). Stabiler Ort, damit
/// ein Login ein In-Place-Update überlebt (siehe webagent_root_stable).
pub fn profiles_dir() -> PathBuf {
    webagent_root_stable().join("profiles")
}

/// profiles/shared/ - Gemeinsames Browser-Profil (wenn shared_browser aktiviert)
pub fn shared_profile_dir() -> PathBuf {
    profiles_dir().join("shared")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testbinary_suffix_ist_unabhaengig_vom_crate_namen() {
        for name in [
            "webagent-0123456789abcdef.exe",
            "webagent_api-5dac752d0b479209.exe",
            "webagent_core-5dac752d0b479209.exe",
            "arch_layers-5dac752d0b479209.exe",
            "webagent_api-0123456789abcdef",
            "zz_audit_shell-0123456789ABCDEF.exe",
        ] {
            assert!(
                is_cargo_test_binary_name(name),
                "Testbinary nicht erkannt: {name}"
            );
        }
    }

    #[test]
    fn produktivbinary_ist_kein_testbinary() {
        for name in [
            "webagent.exe",
            "webagent",
            "webagent-1234.exe",
            "webagent-0123456789abcdefgh.exe",
            "webagent-0123456789abcdef.bak",
        ] {
            assert!(
                !is_cargo_test_binary_name(name),
                "Falsch als Testbinary erkannt: {name}"
            );
        }
    }

    #[test]
    fn unc_pfade_werden_erkannt_lokal_nicht() {
        assert!(is_unc_path(Path::new(r"\\pc1\spielewiese\profiles")));
        assert!(is_unc_path(Path::new("//pc1/share")));
        assert!(path_is_remote(Path::new(r"\\pc1\spielewiese\profiles")));
        assert!(!is_unc_path(Path::new(r"C:\Users\x\webagent\profiles")));
        assert!(!is_unc_path(Path::new("relativer/pfad")));
    }

    #[test]
    fn swarm_base_liegt_bei_remote_base_im_lokalen_root() {
        let remote = Path::new(r"\\pc1\spielewiese\profiles");
        let redirected = swarm_base_dir_for(remote);
        assert!(
            !path_is_remote(&redirected),
            "umgelenkte Swarm-Basis muss lokal sein: {redirected:?}"
        );
        assert!(redirected.starts_with(local_root_stable().join("profiles")));

        // Lokale Basis bleibt unveraendert (Bestandsverhalten ohne Share).
        let local = std::env::temp_dir().join("webagent_local_profiles_test");
        assert_eq!(swarm_base_dir_for(&local), local);
    }

    #[test]
    fn current_host_ist_sanitized_und_nicht_leer() {
        let h = current_host();
        assert!(!h.is_empty());
        assert!(h.len() <= 64);
        assert!(h
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')));
    }
}
