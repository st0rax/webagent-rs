//! Launcher-Anbindung an öffentliches GitHub (st0rax/webagent-rs):
//! Projektstand (TASKBOARD / CURRENT_WORK) und Release-Update der EXE.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use webagent_api::https_client;

const REPO: &str = "st0rax/webagent-rs";
const ASSET_EXE: &str = "webagent-windows-x86_64.exe";
const ASSET_SHA: &str = "webagent-windows-x86_64.exe.sha256";
const ASSET_LOADER: &str = "WebView2Loader.dll";

fn github_get_json(url: &str) -> Result<Value, String> {
    let resp = https_client::https_get(url)?;
    if resp.status == 301 || resp.status == 302 || resp.status == 307 || resp.status == 308 {
        let loc = resp
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("location"))
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("Redirect {status} ohne Location", status = resp.status))?;
        return github_get_json(&loc);
    }
    if resp.status != 200 {
        return Err(format!(
            "HTTP {} von {url}: {}",
            resp.status,
            String::from_utf8_lossy(&resp.body)
                .chars()
                .take(160)
                .collect::<String>()
        ));
    }
    serde_json::from_slice(&resp.body).map_err(|e| format!("JSON von {url}: {e}"))
}

fn github_get_text(url: &str) -> Result<String, String> {
    let resp = https_client::https_get(url)?;
    if resp.status == 301 || resp.status == 302 || resp.status == 307 || resp.status == 308 {
        let loc = resp
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("location"))
            .map(|(_, v)| v.clone())
            .ok_or_else(|| "Redirect ohne Location".to_string())?;
        return github_get_text(&loc);
    }
    if resp.status != 200 {
        return Err(format!("HTTP {} von {url}", resp.status));
    }
    String::from_utf8(resp.body).map_err(|e| format!("UTF-8 von {url}: {e}"))
}

/// Lokale Versionszeile der laufenden EXE (`webagent X.Y.Z (hash)`).
pub fn local_version_line(exe: &Path) -> String {
    match Command::new(exe).arg("--version").output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let err = String::from_utf8_lossy(&out.stderr);
            let line = format!("{text}{err}")
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if line.is_empty() {
                format!("unbekannt ({})", exe.display())
            } else {
                line
            }
        }
        Err(e) => format!("--version fehlgeschlagen: {e}"),
    }
}

fn parse_semver_from_text(text: &str) -> Option<String> {
    // "webagent 0.12.12 (abc)" oder "v0.12.12"
    let re = regex_lite_semver(text)?;
    Some(re)
}

fn regex_lite_semver(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut dots = 0;
            let mut j = i;
            while j < bytes.len() {
                let c = bytes[j];
                if c.is_ascii_digit() {
                    j += 1;
                } else if c == b'.' {
                    dots += 1;
                    j += 1;
                } else {
                    break;
                }
            }
            if dots == 2 && j > start {
                return Some(text[start..j].to_string());
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

fn cmp_semver(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let parse = |s: &str| -> Option<[u64; 3]> {
        let mut parts = s.trim_start_matches('v').split('.');
        Some([
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ])
    };
    let aa = parse(a)?;
    let bb = parse(b)?;
    Some(aa.cmp(&bb))
}

/// Projektstand von GitHub (TASKBOARD + CURRENT_WORK-Kurzfassung).
pub fn project_info_json() -> Result<Value, String> {
    let board_url = format!("https://raw.githubusercontent.com/{REPO}/master/docs/TASKBOARD.json");
    let work_url = format!("https://raw.githubusercontent.com/{REPO}/master/docs/CURRENT_WORK.md");

    let board_raw = github_get_text(&board_url)?;
    let board: Value =
        serde_json::from_str(&board_raw).map_err(|e| format!("TASKBOARD.json: {e}"))?;
    let tasks = board
        .get("tasks")
        .and_then(|t| t.as_array())
        .cloned()
        .unwrap_or_default();
    let total = tasks.len();
    let mut done = 0usize;
    let mut claimed = 0usize;
    let mut free = 0usize;
    let mut other = 0usize;
    for t in &tasks {
        match t.get("status").and_then(|s| s.as_str()).unwrap_or("") {
            "done" => done += 1,
            "claimed" => claimed += 1,
            "free" => free += 1,
            _ => other += 1,
        }
    }
    let pct = if total == 0 {
        0.0
    } else {
        (done as f64) * 100.0 / (total as f64)
    };

    let work_md =
        github_get_text(&work_url).unwrap_or_else(|e| format!("(CURRENT_WORK nicht lesbar: {e})"));
    let summary: String = work_md
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");

    Ok(json!({
        "source": format!("github.com/{REPO} @ master"),
        "as_of": board.get("as_of").cloned().unwrap_or(Value::Null),
        "tasks_total": total,
        "tasks_done": done,
        "tasks_claimed": claimed,
        "tasks_free": free,
        "tasks_other": other,
        "progress_pct": (pct * 10.0).round() / 10.0,
        "summary": summary,
        "taskboard_url": format!("https://github.com/{REPO}/blob/master/docs/TASKBOARD.json"),
        "current_work_url": format!("https://github.com/{REPO}/blob/master/docs/CURRENT_WORK.md"),
    }))
}

#[derive(Debug, Clone)]
struct ReleaseAsset {
    tag: String,
    exe_url: String,
    sha_url: Option<String>,
    loader_url: Option<String>,
    exe_size: Option<u64>,
}

fn latest_release() -> Result<ReleaseAsset, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let v = github_get_json(&url)?;
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or("Release ohne tag_name")?
        .to_string();
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or("Release ohne assets")?;
    let mut exe_url = None;
    let mut sha_url = None;
    let mut loader_url = None;
    let mut exe_size = None;
    for a in assets {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let dl = a
            .get("browser_download_url")
            .and_then(|u| u.as_str())
            .unwrap_or("");
        if dl.is_empty() {
            continue;
        }
        if name == ASSET_EXE {
            exe_url = Some(dl.to_string());
            exe_size = a.get("size").and_then(|s| s.as_u64());
        } else if name == ASSET_SHA {
            sha_url = Some(dl.to_string());
        } else if name == ASSET_LOADER {
            loader_url = Some(dl.to_string());
        }
    }
    Ok(ReleaseAsset {
        tag,
        exe_url: exe_url.ok_or_else(|| format!("Asset {ASSET_EXE} fehlt im Release"))?,
        sha_url,
        loader_url,
        exe_size,
    })
}

/// Vergleich lokale EXE vs. neuestes GitHub-Release.
pub fn update_check_json(exe: &Path) -> Result<Value, String> {
    let local_line = local_version_line(exe);
    let local_ver = parse_semver_from_text(&local_line);
    let rel = latest_release()?;
    let remote_ver = parse_semver_from_text(&rel.tag);
    let update_available = match (&local_ver, &remote_ver) {
        (Some(l), Some(r)) => cmp_semver(l, r) == Some(std::cmp::Ordering::Less),
        _ => !local_line
            .to_lowercase()
            .contains(&rel.tag.trim_start_matches('v').to_lowercase()),
    };
    Ok(json!({
        "local_version": local_line,
        "local_semver": local_ver,
        "remote_tag": rel.tag,
        "remote_semver": remote_ver,
        "update_available": update_available,
        "asset": ASSET_EXE,
        "asset_size": rel.exe_size,
        "source": format!("https://github.com/{REPO}/releases/latest"),
        "exe_dir": exe.parent().map(|p| p.display().to_string()),
        "note": "Quelle der Wahrheit: GitHub-Release-Asset. Update ersetzt nur EXE (+ optional Loader) mit Backup; Profile/Accounts bleiben.",
    }))
}

/// Beendet andere `webagent.exe` mit gleichem Pfad (api serve, Zweit-Launcher).
/// Eigene PID bleibt. Gibt die Zahl gestoppter Prozesse zurück.
#[cfg(windows)]
fn stop_other_instances_of_exe(exe: &Path) -> usize {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let self_pid = std::process::id();
    let exe_lit = exe.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$self={self_pid}; \
         $want=(Resolve-Path -LiteralPath '{exe_lit}' -EA SilentlyContinue | %% {{ $_.Path }}); \
         if (-not $want) {{ $want='{exe_lit}' }}; \
         $want=$want.ToLowerInvariant(); $n=0; \
         Get-CimInstance Win32_Process -Filter \"Name='webagent.exe'\" | ForEach-Object {{ \
           if ($_.ProcessId -eq $self) {{ return }}; \
           $path=$_.ExecutablePath; \
           if (-not $path) {{ try {{ $path=(Get-Process -Id $_.ProcessId -EA Stop).Path }} catch {{}} }}; \
           $hit=$false; \
           if ($path -and $path.ToLowerInvariant() -eq $want) {{ $hit=$true }}; \
           if (-not $hit -and $_.CommandLine -like '*api serve*') {{ $hit=$true }}; \
           if ($hit) {{ Stop-Process -Id $_.ProcessId -Force -EA SilentlyContinue; $n++ }} \
         }}; Write-Output $n"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse::<usize>()
            .unwrap_or(0),
        Err(_) => 0,
    }
}

#[cfg(windows)]
fn rename_running_exe_with_retry(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 1..=8 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                // Kurz warten, bis Kernel/AV den Handle der gestoppten Kinder freigibt.
                std::thread::sleep(std::time::Duration::from_millis(150 * attempt));
                if attempt == 3 || attempt == 6 {
                    let _ = stop_other_instances_of_exe(from);
                }
            }
        }
    }
    Err(last)
}

/// Mindestgröße nach Download. `.sha256` ist bewusst ~70–100 Bytes (nur Hex+Name).
const MIN_DOWNLOAD_EXE: u64 = 1_000_000;
const MIN_DOWNLOAD_SHA: u64 = 64;
const MIN_DOWNLOAD_LOADER: u64 = 10_000;

fn assert_download_size(dest: &Path, min_bytes: u64) -> Result<(), String> {
    let meta = fs::metadata(dest).map_err(|e| e.to_string())?;
    let len = meta.len();
    if len < min_bytes {
        let kind = if dest
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".sha256"))
        {
            "SHA-Datei"
        } else if dest
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            "EXE"
        } else {
            "Datei"
        };
        return Err(format!(
            "{kind} verdächtig klein ({} Bytes, min {min_bytes}): {} — .sha256 ist nur Hex (~93 B), die EXE mehrere MB; nicht vertauschen.",
            len,
            dest.display()
        ));
    }
    Ok(())
}

/// Windows-PE beginnt mit `MZ`. Schützt vor dem Fall, dass die ~93-B-.sha256
/// unter dem EXE-Namen landet (oder umgekehrt).
fn file_starts_with_mz(path: &Path) -> Result<bool, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("{} öffnen: {e}", path.display()))?;
    let mut magic = [0u8; 2];
    use std::io::Read;
    let n = f
        .read(&mut magic)
        .map_err(|e| format!("{} lesen: {e}", path.display()))?;
    Ok(n == 2 && magic == *b"MZ")
}

fn assert_downloaded_exe(path: &Path) -> Result<(), String> {
    assert_download_size(path, MIN_DOWNLOAD_EXE)?;
    if !file_starts_with_mz(path)? {
        let len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        return Err(format!(
            "Download ist keine Windows-EXE (kein MZ-Header, {len} Bytes): {}. \
             Vermutlich wurde die .sha256-Prüfsummendatei als EXE gespeichert — Update abbrechen, Temp leeren, erneut versuchen.",
            path.display()
        ));
    }
    Ok(())
}

fn assert_downloaded_sha(path: &Path) -> Result<String, String> {
    assert_download_size(path, MIN_DOWNLOAD_SHA)?;
    if file_starts_with_mz(path)? {
        return Err(format!(
            "SHA-Download sieht aus wie eine EXE (MZ-Header): {}. \
             Falsches Asset — erwartet Text mit 64 Hex-Zeichen.",
            path.display()
        ));
    }
    let text = fs::read_to_string(path).map_err(|e| format!("SHA lesen: {e}"))?;
    parse_sha256_file(&text).ok_or_else(|| {
        format!(
            "SHA-Datei unlesbar/ungültig (keine 64 Hex-Zeichen): {}",
            path.display()
        )
    })
}

fn download_url_to_file(url: &str, dest: &Path, min_bytes: u64) -> Result<(), String> {
    // PowerShell: Redirects + große Binaries (EXE ~12 MB > HTTPS-Client-Limit).
    let dest_s = dest.to_string_lossy().replace('\'', "''");
    let url_s = url.replace('\'', "''");
    let script = format!(
        "$ProgressPreference='SilentlyContinue'; \
         Invoke-WebRequest -Uri '{url_s}' -OutFile '{dest_s}' -UseBasicParsing -MaximumRedirection 8"
    );
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .output()
        .map_err(|e| format!("powershell download: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Download fehlgeschlagen: {}",
            String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(240)
                .collect::<String>()
        ));
    }
    if !dest.is_file() {
        return Err(format!("Download-Ziel fehlt: {}", dest.display()));
    }
    assert_download_size(dest, min_bytes)
}

fn file_sha256_hex(path: &Path) -> Result<String, String> {
    // Kein extra Hash-Crate in webui: PowerShell Get-FileHash.
    let path_s = path.to_string_lossy().replace('\'', "''");
    let script =
        format!("(Get-FileHash -LiteralPath '{path_s}' -Algorithm SHA256).Hash.ToLowerInvariant()");
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .output()
        .map_err(|e| format!("Get-FileHash: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Get-FileHash fehlgeschlagen: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let hash = String::from_utf8_lossy(&out.stdout)
        .trim()
        .to_ascii_lowercase();
    if hash.len() != 64 {
        return Err(format!("ungültiger SHA-256: {hash}"));
    }
    Ok(hash)
}

fn parse_sha256_file(text: &str) -> Option<String> {
    // "deadbeef...  webagent-windows-x86_64.exe" oder nur Hex.
    let first = text.split_whitespace().next()?.trim();
    if first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(first.to_ascii_lowercase())
    } else {
        None
    }
}

fn stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| {
            let t = d.as_secs();
            format!("{t}")
        })
        .unwrap_or_else(|_| "0".into())
}

/// Lädt neuestes Release, prüft SHA, Backup, ersetzt EXE (Profile unberührt).
pub fn apply_update(exe: &Path) -> Result<Value, String> {
    let exe_dir = exe
        .parent()
        .ok_or("EXE ohne Elternverzeichnis")?
        .to_path_buf();
    let rel = latest_release()?;
    let tmp = std::env::temp_dir().join(format!("webagent-update-{}", stamp()));
    fs::create_dir_all(&tmp).map_err(|e| format!("temp dir: {e}"))?;
    let new_exe = tmp.join(ASSET_EXE);
    let sha_path = tmp.join(ASSET_SHA);

    // EXE zuerst: Größe + MZ-Header (nie die .sha256 als „EXE“ akzeptieren).
    download_url_to_file(&rel.exe_url, &new_exe, MIN_DOWNLOAD_EXE).inspect_err(|_| {
        let _ = fs::remove_dir_all(&tmp);
    })?;
    if let Err(e) = assert_downloaded_exe(&new_exe) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if let Some(sha_url) = &rel.sha_url {
        // .sha256 ist nur eine Zeile Hex (~93 Bytes) — nicht mit EXE-Mindestgröße prüfen.
        download_url_to_file(sha_url, &sha_path, MIN_DOWNLOAD_SHA).map_err(|e| {
            let _ = fs::remove_dir_all(&tmp);
            format!("SHA-Download: {e}")
        })?;
        let exp = match assert_downloaded_sha(&sha_path) {
            Ok(h) => h,
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                return Err(e);
            }
        };
        let got = file_sha256_hex(&new_exe).inspect_err(|_| {
            let _ = fs::remove_dir_all(&tmp);
        })?;
        if got != exp {
            let _ = fs::remove_dir_all(&tmp);
            return Err(format!("SHA-256 mismatch: erwartet {exp}, erhalten {got}"));
        }
    }

    // Smoke: neue EXE muss --version antworten (WorkingDirectory=exe_dir für Loader).
    // Niemals die .sha256 hier übergeben — nur new_exe nach MZ-Check.
    let ver = Command::new(&new_exe)
        .arg("--version")
        .current_dir(&exe_dir)
        .output()
        .map_err(|e| {
            let _ = fs::remove_dir_all(&tmp);
            format!(
                "neue EXE --version fehlgeschlagen ({e}). \
                 Wenn die Meldung nach einer winzigen Datei klingt: .sha256 ist Prüfsumme, keine EXE."
            )
        })?;
    if !ver.status.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!(
            "neue EXE startet nicht (--version Exit {:?}). Datei ist PE/MZ-ok, aber Start schlug fehl.",
            ver.status.code()
        ));
    }
    let new_ver_line = {
        let t = String::from_utf8_lossy(&ver.stdout);
        let e = String::from_utf8_lossy(&ver.stderr);
        format!("{t}{e}")
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };

    let backup_root = exe_dir.join("backups");
    fs::create_dir_all(&backup_root).map_err(|e| format!("backup dir: {e}"))?;
    let backup = backup_root.join(format!("launcher-update-{}", stamp()));
    fs::create_dir_all(&backup).map_err(|e| format!("backup mkdir: {e}"))?;
    let backup_exe = backup.join("webagent.exe");
    fs::copy(exe, &backup_exe).map_err(|e| format!("Backup der laufenden EXE: {e}"))?;

    // Windows: laufende EXE umbenennen, dann neue hineinlegen.
    // Mehrere webagent.exe (api serve + Doppel-Launcher) halten die Datei —
    // ACCESS_DENIED (os error 5). Zuerst Geschwister beenden, dann Retry.
    let previous = exe_dir.join("webagent.exe.previous");
    let _ = fs::remove_file(&previous);
    #[cfg(windows)]
    {
        let stopped = stop_other_instances_of_exe(exe);
        rename_running_exe_with_retry(exe, &previous).map_err(|e| {
            format!(
                "Laufende EXE konnte nicht umbenannt werden ({e}). \
                 Andere Instanzen gestoppt: {stopped}. \
                 Launcher/Bridge beenden und erneut versuchen."
            )
        })?;
        fs::copy(&new_exe, exe).map_err(|e| {
            // Rollback-Versuch
            let _ = fs::rename(&previous, exe);
            format!("Neue EXE kopieren fehlgeschlagen: {e}")
        })?;
    }
    #[cfg(not(windows))]
    {
        fs::copy(&new_exe, exe).map_err(|e| format!("EXE ersetzen: {e}"))?;
    }

    let mut loader_updated = false;
    if let Some(loader_url) = &rel.loader_url {
        let loader_dest = exe_dir.join(ASSET_LOADER);
        let loader_tmp = tmp.join(ASSET_LOADER);
        if download_url_to_file(loader_url, &loader_tmp, MIN_DOWNLOAD_LOADER).is_ok() {
            if loader_dest.exists() {
                let _ = fs::copy(&loader_dest, backup.join(ASSET_LOADER));
            }
            if fs::copy(&loader_tmp, &loader_dest).is_ok() {
                loader_updated = true;
            }
        }
    }

    // Spielewiese state.json: SHA/Version anpassen, wenn vorhanden — keine Profile anfassen.
    let state_path = exe_dir.join("state.json");
    let mut state_updated = false;
    if state_path.is_file() {
        if let Ok(old) = fs::read_to_string(&state_path) {
            let _ = fs::write(backup.join("state.json"), &old);
            if let Ok(new_sha) = file_sha256_hex(exe) {
                let mut new_state = old.clone();
                let sha_re = regex_replace_json_string(&old, "binary_sha256", &new_sha);
                if let Some(s) = sha_re {
                    new_state = s;
                }
                let ver_re = regex_replace_json_string(&new_state, "binary_version", &new_ver_line);
                if let Some(s) = ver_re {
                    new_state = s;
                }
                if new_state != old && fs::write(&state_path, new_state).is_ok() {
                    state_updated = true;
                }
            }
        }
    }

    let _ = fs::remove_dir_all(&tmp);
    webagent_core::session_log::append_meta(
        "launcher_update",
        json!({
            "tag": rel.tag,
            "backup": backup.display().to_string(),
            "new_version": new_ver_line,
            "loader_updated": loader_updated,
            "state_updated": state_updated,
        }),
    );

    Ok(json!({
        "message": format!(
            "Update auf {} installiert ({new_ver_line}). Backup: {}. Bitte Launcher neu starten.",
            rel.tag,
            backup.display()
        ),
        "tag": rel.tag,
        "new_version": new_ver_line,
        "backup": backup.display().to_string(),
        "loader_updated": loader_updated,
        "state_updated": state_updated,
        "profiles_touched": false,
        "restart_required": true,
    }))
}

fn regex_replace_json_string(json: &str, key: &str, value: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let after = &json[idx + needle.len()..];
    let colon = after.find(':')?;
    let rest = &after[colon + 1..];
    let start_quote = rest.find('"')?;
    let value_start = start_quote + 1;
    let value_rest = &rest[value_start..];
    let end_quote = value_rest.find('"')?;
    let abs_start = idx + needle.len() + colon + 1 + value_start;
    let abs_end = abs_start + end_quote;
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = String::with_capacity(json.len() + escaped.len());
    out.push_str(&json[..abs_start]);
    out.push_str(&escaped);
    out.push_str(&json[abs_end..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semver_from_version_line() {
        assert_eq!(
            parse_semver_from_text("webagent 0.12.12 (abc1234)").as_deref(),
            Some("0.12.12")
        );
        assert_eq!(
            parse_semver_from_text("v0.12.13").as_deref(),
            Some("0.12.13")
        );
    }

    #[test]
    fn cmp_semver_orders() {
        assert_eq!(
            cmp_semver("0.12.12", "0.12.13"),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(
            cmp_semver("0.12.13", "0.12.13"),
            Some(std::cmp::Ordering::Equal)
        );
    }

    #[test]
    fn parse_sha_file() {
        assert_eq!(
            parse_sha256_file(
                "aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899  webagent-windows-x86_64.exe\n"
            )
            .as_deref(),
            Some("aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899")
        );
    }

    #[test]
    fn rejects_sha_text_posing_as_exe_and_exe_posing_as_sha() {
        let dir = std::env::temp_dir().join(format!("webagent-mz-{}", stamp()));
        fs::create_dir_all(&dir).unwrap();
        let fake_exe = dir.join(ASSET_EXE);
        let sha_body =
            "a1fa4a36c6ef34a1445a1588b2988922288867c5886cb779a5971f3bc6ed2268  webagent-windows-x86_64.exe\n";
        fs::write(&fake_exe, sha_body).unwrap();
        assert!(
            assert_downloaded_exe(&fake_exe).is_err(),
            "93-B-SHA unter .exe-Namen muss scheitern"
        );
        let sha_path = dir.join(ASSET_SHA);
        // MZ-Header + Padding → fälschlich als SHA geliefert.
        let mut pe = b"MZ".to_vec();
        pe.extend(std::iter::repeat_n(0u8, 200));
        fs::write(&sha_path, &pe).unwrap();
        assert!(
            assert_downloaded_sha(&sha_path).is_err(),
            "EXE-Bytes als .sha256 müssen scheitern"
        );
        fs::write(&sha_path, sha_body).unwrap();
        assert_eq!(
            assert_downloaded_sha(&sha_path).unwrap().len(),
            64,
            "echte SHA-Zeile ok"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_asset_size_93_bytes_is_accepted() {
        // Reales Release-Asset ist ~93 Bytes — der alte 1024-Byte-Floor brach Update.
        let dir = std::env::temp_dir().join(format!("webagent-sha-size-{}", stamp()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("webagent-windows-x86_64.exe.sha256");
        // Typische Release-.sha256: 64 Hex + Dateiname, klar unter 1024.
        let body = "a1fa4a36c6ef34a1445a1588b2988922288867c5886cb779a5971f3bc6ed2268  webagent-windows-x86_64.exe\n";
        assert!(
            (64..1024).contains(&body.len()),
            "Fixture-Länge {} muss unter altem 1024-Floor liegen",
            body.len()
        );
        fs::write(&path, body).unwrap();
        assert_download_size(&path, MIN_DOWNLOAD_SHA).expect("kleine .sha256 muss ok sein");
        assert!(
            assert_download_size(&path, MIN_DOWNLOAD_EXE).is_err(),
            "EXE-Mindestgröße gilt nicht für .sha256"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_real_release_sha256_passes_size_gate() {
        // Live gegen GitHub: genau der Pfad, der 0.12.18 Update gekillt hat.
        let rel = match latest_release() {
            Ok(r) => r,
            Err(e) => {
                eprintln!("skip (kein Netz/GitHub): {e}");
                return;
            }
        };
        let Some(sha_url) = rel.sha_url.clone() else {
            panic!("Release ohne .sha256-Asset");
        };
        let dir = std::env::temp_dir().join(format!("webagent-sha-dl-{}", stamp()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(ASSET_SHA);
        download_url_to_file(&sha_url, &path, MIN_DOWNLOAD_SHA)
            .unwrap_or_else(|e| panic!("echter .sha256-Download muss ok sein: {e}"));
        let text = fs::read_to_string(&path).unwrap();
        let hash = parse_sha256_file(&text).expect("parse .sha256");
        assert_eq!(hash.len(), 64);
        let len = fs::metadata(&path).unwrap().len();
        assert!(
            len < 1024,
            "Regression: .sha256 bleibt klein ({len}); Floor 1024 wäre falsch"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_json_string_field() {
        let j = r#"{ "binary_sha256": "OLD", "binary_version": "webagent 0.1" }"#;
        let n = regex_replace_json_string(j, "binary_sha256", "NEW").unwrap();
        assert!(n.contains("\"binary_sha256\": \"NEW\"") || n.contains("\"NEW\""));
        let n2 = regex_replace_json_string(&n, "binary_version", "webagent 0.2 (x)").unwrap();
        assert!(n2.contains("webagent 0.2 (x)"));
    }
}
