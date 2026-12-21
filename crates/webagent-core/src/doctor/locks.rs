//! Dateisystem-Helfer des Doctors: Selektor-mtime und Chromium-Profil-Lock-Files.

use std::fs;
use std::path::Path;

/// ISO-8601 mtime einer Datei, leerer String wenn nicht lesbar.
pub fn stat_mtime(path: &str) -> String {
    if let Ok(metadata) = fs::metadata(path) {
        if let Ok(modified) = metadata.modified() {
            if let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH) {
                let secs = duration.as_secs() as i64;
                let (y, mo, d, h, mi, s) = crate::civil_utc(secs);
                return format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", y, mo, d, h, mi, s);
            }
        }
    }
    String::new()
}

/// Singleton-Lock-Files eines Chromium-Profils finden.
pub fn find_lock_files(profile_dir: &str) -> Vec<String> {
    let mut locks = Vec::new();

    if profile_dir.is_empty() || !Path::new(profile_dir).is_dir() {
        return locks;
    }

    // Hauptverzeichnis prüfen
    if let Ok(entries) = fs::read_dir(profile_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name == "SingletonLock"
                    || name == "SingletonCookie"
                    || name == "SingletonSocket"
                    || name.starts_with(".org.chromium.Chromium.")
                {
                    locks.push(name.to_string());
                }
            }
        }
    }

    // Default-Subdir prüfen
    let default_dir = Path::new(profile_dir).join("Default");
    if default_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&default_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name == "SingletonLock"
                        || name == "SingletonCookie"
                        || name == "SingletonSocket"
                        || name.starts_with(".org.chromium.Chromium.")
                    {
                        locks.push(format!("Default/{}", name));
                    }
                }
            }
        }
    }

    locks
}
