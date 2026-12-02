//! Gemessene Eingabelängen der Brain-Oberflächen — einmal ermitteln, dauerhaft
//! nutzen.
//!
//! Warum gemessen und nicht geschätzt: die Grenze ist nicht das Kontextfenster
//! des Modells, sondern die Eingabelänge der jeweiligen Weboberfläche. Die ist
//! je Anbieter verschieden, nirgends dokumentiert und ändert sich, wenn ein
//! Anbieter sein Frontend anfasst. Ein geratener Wert ist entweder zu klein
//! (dann liest sich ein Brain scheibchenweise durch Dateien) oder zu groß (dann
//! lehnt die Oberfläche ab und der Turn ist verloren).
//!
//! Die Messung läuft einmal je Brain und landet in
//! `<data>/brain_limits.json`. Kommt später ein Brain dazu, fehlt sein Eintrag
//! und es wird beim nächsten Lauf nachgemessen — ohne die bereits bekannten
//! erneut zu befragen.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Ein gemessener Eintrag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainLimit {
    /// Größte Zeichenzahl, die nachweislich angenommen wurde.
    pub accepted_chars: usize,
    /// Kleinste Zeichenzahl, die nachweislich abgelehnt wurde (falls bekannt).
    #[serde(default)]
    pub rejected_chars: Option<usize>,
    /// Wann gemessen (`now_rfc3339`).
    pub measured_at: String,
    /// Womit die Ablehnung erkannt wurde — für die Nachvollziehbarkeit.
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LimitStore {
    #[serde(default)]
    pub brains: BTreeMap<String, BrainLimit>,
}

pub fn store_path() -> PathBuf {
    crate::config::data_dir().join("brain_limits.json")
}

pub fn load() -> LimitStore {
    load_at(&store_path())
}

pub fn load_at(path: &PathBuf) -> LimitStore {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_at(store: &LimitStore, path: &PathBuf) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    std::fs::write(path, body)
}

/// Gemessene Annahmegrenze eines Brains, falls vorhanden.
pub fn accepted_chars(brain_id: &str) -> Option<usize> {
    load().brains.get(brain_id).map(|l| l.accepted_chars)
}

/// Die Brain-ID als Auflösungsquelle für `config::max_observation_chars_for`.
/// Die Messdatei bleibt hier; `config` bekommt nur den aufgelösten Wert.
impl crate::config::AcceptedChars for &str {
    fn accepted_chars(&self) -> Option<usize> {
        accepted_chars(self)
    }
}

/// Prüft, ob ein konfiguriertes Token-Limit gültig ist.
/// Ein Limit von 0 oder ein negativer Wert wird als ungültig abgelehnt.
fn check_token_limit(limit: i64) -> Result<(), String> {
    if limit <= 0 {
        Err("Token-Limit muss positiv sein".to_string())
    } else {
        Ok(())
    }
}

/// Brains ohne Messwert — genau die, die noch befragt werden müssen.
pub fn unmeasured(brains: &[String]) -> Vec<String> {
    let store = load();
    brains
        .iter()
        .filter(|b| !store.brains.contains_key(*b))
        .cloned()
        .collect()
}

/// Ergebnis eintragen und sichern.
pub fn record(brain_id: &str, limit: BrainLimit) -> std::io::Result<()> {
    if let Err(msg) = check_token_limit(limit.accepted_chars as i64) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, msg));
    }
    let path = store_path();
    let mut store = load_at(&path);
    store.brains.insert(brain_id.to_string(), limit);
    save_at(&store, &path)
}

/// Ergebnis eines einzelnen Sendeversuchs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// Die Oberflaeche hat die Eingabe angenommen.
    Accepted,
    /// Die Oberflaeche hat wegen der Laenge abgelehnt.
    Rejected,
    /// Kein Laengenproblem (Login, Kontingent, Netz): Suche abbrechen.
    Aborted(String),
}

/// Steuerung der Suche.
#[derive(Debug, Clone)]
pub struct SearchConfig {
    /// Erste Probengroesse.
    pub start: usize,
    /// Obergrenze, ueber die nicht hinaus gemessen wird.
    pub ceiling: usize,
    /// Genauigkeit: die Schachtelung endet, wenn der Abstand zwischen letztem
    /// angenommenen und erstem abgelehnten Wert darunter liegt.
    pub tolerance: usize,
    /// Notbremse gegen Endlosschleifen und Kontingentverbrauch.
    pub max_probes: usize,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            start: 100_000,
            ceiling: 2_000_000,
            tolerance: 10_000,
            max_probes: 24,
        }
    }
}

/// Ergebnis der Suche.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResult {
    /// Groesster nachweislich angenommener Wert.
    pub accepted: Option<usize>,
    /// Kleinster nachweislich abgelehnter Wert.
    pub rejected: Option<usize>,
    /// Anzahl tatsaechlich gesendeter Proben.
    pub probes: usize,
    /// Gesetzt, wenn abgebrochen wurde (kein Laengenproblem).
    pub aborted: Option<String>,
    /// Wahr, wenn die Obergrenze angenommen wurde und nie eine Ablehnung kam —
    /// dann ist `accepted` nur eine untere Schranke, KEINE Grenze.
    pub hit_ceiling: bool,
}

/// Sucht die echte Laengengrenze: erst verdoppeln bis zur ersten Ablehnung,
/// dann zwischen letztem angenommenen und erstem abgelehnten Wert schachteln.
///
/// Warum nicht die alte feste Leiter: die endete bei 100.000 und meldete deren
/// Annahme als „Grenze". Vier Brains standen daraufhin mit
/// `accepted=100000, rejected=null` in der Datei — das heisst „bis hierhin
/// angenommen, nie abgelehnt" und eben NICHT „hier ist Schluss".
///
/// `probe` ist eine reine Ja/Nein-Closure, damit die Suchlogik ohne Browser
/// testbar ist (wie `design_vote` seine Query-Closure hereinreicht).
pub fn search_limit<F>(cfg: &SearchConfig, mut probe: F) -> SearchResult
where
    F: FnMut(usize) -> ProbeOutcome,
{
    let mut out = SearchResult::default();
    let ceiling = cfg.ceiling.max(1);
    let tolerance = cfg.tolerance.max(1);
    let mut groesse = cfg.start.clamp(1, ceiling);

    // Phase 1: verdoppeln, bis abgelehnt wird oder die Decke erreicht ist.
    loop {
        if out.probes >= cfg.max_probes {
            return out;
        }
        out.probes += 1;
        match probe(groesse) {
            ProbeOutcome::Accepted => {
                out.accepted = Some(groesse);
                if groesse >= ceiling {
                    out.hit_ceiling = true;
                    return out;
                }
                groesse = groesse.saturating_mul(2).min(ceiling);
            }
            ProbeOutcome::Rejected => {
                out.rejected = Some(groesse);
                break;
            }
            ProbeOutcome::Aborted(grund) => {
                out.aborted = Some(grund);
                return out;
            }
        }
    }

    // Phase 2: Intervallschachtelung zwischen bekannt gut und bekannt schlecht.
    let mut lo = out.accepted.unwrap_or(0);
    let mut hi = out.rejected.expect("Phase 2 nur nach einer Ablehnung");
    while hi.saturating_sub(lo) > tolerance {
        if out.probes >= cfg.max_probes {
            return out;
        }
        let mid = lo + (hi - lo) / 2;
        if mid <= lo || mid >= hi {
            break;
        }
        out.probes += 1;
        match probe(mid) {
            ProbeOutcome::Accepted => {
                lo = mid;
                out.accepted = Some(mid);
            }
            ProbeOutcome::Rejected => {
                hi = mid;
                out.rejected = Some(mid);
            }
            ProbeOutcome::Aborted(grund) => {
                out.aborted = Some(grund);
                return out;
            }
        }
    }
    out
}

/// Erkennt an der Antwort (oder am Fehler), ob die Oberflaeche die Eingabe
/// abgelehnt hat.
///
/// Storax' Hinweis vom 30.07.2026: die Oberflaechen schneiden nicht still ab,
/// sie melden eine ueberschrittene Zeichenlaenge. Genau diese Meldungen werden
/// hier erkannt — plus die Faelle, in denen das Senden gar nicht erst gelingt.
pub fn looks_like_length_rejection(text: &str) -> bool {
    let low = text.to_lowercase();
    [
        "zu lang",
        "too long",
        "maximum length",
        "max length",
        "character limit",
        "zeichenlimit",
        "zeichenbegrenzung",
        "exceeds",
        "überschritten",
        "ueberschritten",
        "message is too long",
        "prompt is too long",
        "reduce the length",
        "kürzen",
        "kuerzen",
        // Deutsche Oberflaechen (Storax' Konten sind teils auf Deutsch)
        "zu viele zeichen",
        "maximale länge",
        "maximale laenge",
        "höchstlänge",
        "hoechstlaenge",
        "kürzere nachricht",
        "kuerzere nachricht",
        "verkürze",
        "verkuerze",
        "eingabe ist zu",
        "nachricht ist zu",
        // Englische Varianten weiterer Oberflaechen
        "too many characters",
        "shorten your",
        "shorter message",
        "input is too long",
        "text is too long",
        "context length",
        "conversation is too long",
        // Chinesische Oberflaechen (deepseek, kimi, zai)
        "太长",
        "过长",
        "字数限制",
        "超出长度",
        "超过字数",
        // Soft-Cap / ContentCheck der Bridge (T-1030): Gemini ~32k kuerzt still,
        // die Bridge meldet `prompt_zu_lang` oder ContentCheck pasted≪expected.
        // Ohne diese Marker verbucht measure-limits das als „kein Laengenproblem".
        "prompt_zu_lang",
        "contentcheck",
        "content_check",
        "composer-inhalt unvollstaendig",
        "composer enthaelt nur",
        "eingabe wurde gekuerzt",
        "wurde gekuerzt",
    ]
    .iter()
    .any(|m| low.contains(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Zwei Tests schreiben nacheinander in denselben Store-Pfad; ohne Lock
    // koennen sie sich im Parallellauf gegenseitig die Datei wegziehen.
    static STORE_LOCK: Mutex<()> = Mutex::new(());

    fn tmp_store() -> PathBuf {
        let n = std::process::id();
        std::env::temp_dir().join(format!("webagent_limits_test_{n}.json"))
    }

    /// Closure-Fabrik: alles bis `grenze` wird angenommen, darueber abgelehnt.
    fn brain_mit_grenze(grenze: usize) -> impl FnMut(usize) -> ProbeOutcome {
        move |n| {
            if n <= grenze {
                ProbeOutcome::Accepted
            } else {
                ProbeOutcome::Rejected
            }
        }
    }

    #[test]
    fn schachtelung_findet_die_grenze() {
        let cfg = SearchConfig {
            start: 100_000,
            ceiling: 2_000_000,
            tolerance: 10_000,
            max_probes: 40,
        };
        for grenze in [150_000usize, 320_000, 999_999, 1_500_000] {
            let r = search_limit(&cfg, brain_mit_grenze(grenze));
            let acc = r.accepted.expect("angenommener Wert");
            let rej = r.rejected.expect("abgelehnter Wert");
            assert!(acc <= grenze, "angenommen {acc} > echte Grenze {grenze}");
            assert!(rej > grenze, "abgelehnt {rej} <= echte Grenze {grenze}");
            assert!(
                rej - acc <= cfg.tolerance,
                "Intervall {acc}..{rej} nicht eingegrenzt"
            );
            assert!(!r.hit_ceiling);
        }
    }

    #[test]
    fn nie_abgelehnt_meldet_nur_untere_schranke() {
        let cfg = SearchConfig {
            start: 100_000,
            ceiling: 800_000,
            tolerance: 10_000,
            max_probes: 40,
        };
        let r = search_limit(&cfg, brain_mit_grenze(usize::MAX));
        assert_eq!(r.accepted, Some(800_000));
        assert_eq!(r.rejected, None, "ohne Ablehnung darf keine Grenze stehen");
        assert!(r.hit_ceiling, "Deckentreffer muss kenntlich sein");
    }

    #[test]
    fn schon_die_erste_probe_abgelehnt_sucht_nach_unten() {
        let cfg = SearchConfig {
            start: 100_000,
            ceiling: 2_000_000,
            tolerance: 5_000,
            max_probes: 40,
        };
        let r = search_limit(&cfg, brain_mit_grenze(20_000));
        let acc = r.accepted.expect("angenommener Wert");
        let rej = r.rejected.expect("abgelehnter Wert");
        assert!(acc <= 20_000 && rej > 20_000);
        assert!(rej - acc <= cfg.tolerance);
    }

    #[test]
    fn keine_endlosschleife_bei_widerspruechlichem_brain() {
        // Brain antwortet zufaellig-wechselnd: die Suche muss trotzdem enden.
        let mut i = 0usize;
        let cfg = SearchConfig {
            start: 100_000,
            ceiling: 2_000_000,
            tolerance: 1,
            max_probes: 12,
        };
        let r = search_limit(&cfg, |_| {
            i += 1;
            if i.is_multiple_of(2) {
                ProbeOutcome::Accepted
            } else {
                ProbeOutcome::Rejected
            }
        });
        assert!(r.probes <= 12, "Notbremse muss greifen: {}", r.probes);
    }

    #[test]
    fn abbruch_beendet_die_suche_ohne_wert() {
        let cfg = SearchConfig::default();
        let mut n = 0usize;
        let r = search_limit(&cfg, |_| {
            n += 1;
            ProbeOutcome::Aborted("nicht angemeldet".to_string())
        });
        assert_eq!(n, 1, "nach Abbruch darf nicht weitergeraten werden");
        assert_eq!(r.accepted, None);
        assert!(r.aborted.is_some());
    }

    #[test]
    fn deutsche_und_chinesische_ablehnungen_werden_erkannt() {
        assert!(looks_like_length_rejection(
            "Deine Eingabe ist zu umfangreich — bitte verkürze sie"
        ));
        assert!(looks_like_length_rejection("Zu viele Zeichen"));
        assert!(looks_like_length_rejection("消息太长，请缩短后重试"));
        assert!(looks_like_length_rejection("输入内容过长"));
        assert!(!looks_like_length_rejection("Alles klar, ich fange an."));
    }

    #[test]
    fn ablehnung_wird_an_der_meldung_erkannt() {
        assert!(looks_like_length_rejection(
            "Deine Nachricht ist zu lang. Bitte kürzen."
        ));
        assert!(looks_like_length_rejection(
            "Your message is too long. Please reduce the length."
        ));
        assert!(looks_like_length_rejection("Zeichenlimit überschritten"));
        // Eine normale Antwort darf nicht als Ablehnung gelten.
        assert!(!looks_like_length_rejection(
            "OK, ich habe die Datei gelesen und schlage folgende Aenderung vor."
        ));
    }

    #[test]
    fn soft_cap_und_contentcheck_gelten_als_laengenablehnung() {
        assert!(looks_like_length_rejection(
            "prompt_zu_lang: gemini nimmt maximal 24000 Zeichen an (gemessen), erhalten 99868; bitte Kontext verkleinern"
        ));
        assert!(looks_like_length_rejection(
            "send_phase=content_check: Composer-Inhalt unvollstaendig (ContentCheck; pasted=32000 expected=99868)"
        ));
        assert!(looks_like_length_rejection(
            "send_phase=content_check: Composer enthaelt nur 32000 von 99868 Zeichen (Eingabe wurde gekuerzt)"
        ));
        assert!(!looks_like_length_rejection(
            "Navigation timeout nach 15s — Seite antwortet nicht"
        ));
    }

    #[test]
    fn speichern_und_lesen_ueberlebt_den_roundtrip() {
        let path = tmp_store();
        let _ = std::fs::remove_file(&path);
        let mut store = LimitStore::default();
        store.brains.insert(
            "deepseek".to_string(),
            BrainLimit {
                accepted_chars: 50_000,
                rejected_chars: Some(100_000),
                measured_at: "2026-07-30T18:00:00+00:00".to_string(),
                note: "Leiter".to_string(),
            },
        );
        save_at(&store, &path).expect("schreibbar");
        let gelesen = load_at(&path);
        assert_eq!(gelesen.brains["deepseek"].accepted_chars, 50_000);
        assert_eq!(gelesen.brains["deepseek"].rejected_chars, Some(100_000));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn kaputte_datei_ist_kein_harter_fehler() {
        let path =
            std::env::temp_dir().join(format!("webagent_limits_bad_{}.json", std::process::id()));
        std::fs::write(&path, "{ das ist kein json").expect("schreibbar");
        assert!(load_at(&path).brains.is_empty(), "leerer Store statt Panik");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn limit_null_wird_abgelehnt() {
        assert!(check_token_limit(0).is_err());
    }

    #[test]
    fn limit_negativ_wird_abgelehnt() {
        assert!(check_token_limit(-1).is_err());
        assert!(check_token_limit(-1000).is_err());
    }

    #[test]
    fn limit_positiv_wird_akzeptiert() {
        assert!(check_token_limit(1).is_ok());
        assert!(check_token_limit(50_000).is_ok());
    }

    #[test]
    fn token_limit_pruefung_bleibt_erfolgreich() {
        let _guard = STORE_LOCK.lock().expect("Store-Lock");
        let path = store_path();
        let _ = std::fs::remove_file(&path);
        let limit = BrainLimit {
            accepted_chars: 50_000,
            rejected_chars: Some(100_000),
            measured_at: "2026-08-14T12:00:00+00:00".to_string(),
            note: "Test".to_string(),
        };
        record("test_brain", limit).expect("gueltiges Limit muss gespeichert werden");
        let store = load_at(&path);
        assert_eq!(store.brains["test_brain"].accepted_chars, 50_000);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn brain_id_wird_zum_config_parameter_aufgeloest() {
        use crate::config::{max_observation_chars_for, AcceptedChars};

        let _guard = STORE_LOCK.lock().expect("Store-Lock");
        let path = store_path();
        let _ = std::fs::remove_file(&path);
        record(
            "t1000_impl_brain",
            BrainLimit {
                accepted_chars: 90_000,
                rejected_chars: None,
                measured_at: "2026-11-26T10:00:00+00:00".to_string(),
                note: "T-1000".to_string(),
            },
        )
        .expect("gueltiges Limit muss gespeichert werden");

        assert_eq!(
            AcceptedChars::accepted_chars(&"t1000_impl_brain"),
            Some(90_000)
        );
        // Beide Wege laufen durch dieselbe Env-Override-Logik; die Gleichheit
        // gilt deshalb unabhaengig davon, ob WEBAGENT_MAX_OBSERVATION_CHARS
        // in der Testumgebung gesetzt ist.
        assert_eq!(
            max_observation_chars_for("t1000_impl_brain"),
            max_observation_chars_for(Some(90_000))
        );
        let _ = std::fs::remove_file(&path);
    }
}
