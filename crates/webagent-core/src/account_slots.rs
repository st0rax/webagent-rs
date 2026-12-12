//! Mehrere Login-Profile (Account-Slots) pro Brain.
//!
//! `acct-1` zeigt immer auf das kanonische `profiles/<brain>` (Backcompat).
//! Weitere Slots liegen unter `profiles/<brain>__acct-N`. Registry:
//! `data/accounts/<brain>.json`.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::{data_dir, profiles_dir};

thread_local! {
    /// Temporaerer Profil-Override fuer Relay/Factory (ein Thread = ein Turn).
    static THREAD_PROFILE_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Setzt den Thread-Override fuer die Dauer von `f` (Relay-Backend-Erzeugung).
pub fn with_thread_profile<R>(dir: PathBuf, f: impl FnOnce() -> R) -> R {
    THREAD_PROFILE_OVERRIDE.with(|cell| {
        let prev = cell.replace(Some(dir));
        let out = f();
        cell.replace(prev);
        out
    })
}

/// Aktueller Thread-Override, falls gesetzt.
pub fn thread_profile_override() -> Option<PathBuf> {
    THREAD_PROFILE_OVERRIDE.with(|cell| cell.borrow().clone())
}

pub const PRIMARY_SLOT_ID: &str = "acct-1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountSlot {
    pub id: String,
    pub label: String,
    /// Absoluter Profilpfad (WebView user-data-dir).
    pub dir: String,
    /// Letzter bekannter Login-Status (Launcher-Probe / nach Login).
    #[serde(default)]
    pub logged_in: Option<bool>,
    /// Best-effort E-Mail/Anzeigename aus DOM-Probe oder nach Login.
    /// Fehlt oft (Cookie-only, Provider ohne sichtbare Mail) — kein Fehler.
    #[serde(default)]
    pub email: Option<String>,
    /// Unix-Sekunden: Slot bis dahin bei Kontingent ueberspringen.
    #[serde(default)]
    pub cooldown_until: Option<i64>,
    /// `Some(false)` = nicht im Run-/Failover-Pool. `None`/`Some(true)` = im Pool
    /// (Default fuer bestehende Registries ohne Feld).
    #[serde(default)]
    pub in_pool: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountRegistry {
    pub active: String,
    pub slots: Vec<AccountSlot>,
}

impl AccountRegistry {
    pub fn active_slot(&self) -> Option<&AccountSlot> {
        self.slots.iter().find(|s| s.id == self.active)
    }

    pub fn slot(&self, id: &str) -> Option<&AccountSlot> {
        self.slots.iter().find(|s| s.id == id)
    }
}

fn accounts_dir() -> PathBuf {
    data_dir().join("accounts")
}

pub fn registry_path(brain: &str) -> PathBuf {
    accounts_dir().join(format!("{brain}.json"))
}

pub fn primary_dir(brain: &str) -> PathBuf {
    profiles_dir().join(brain)
}

pub fn slot_profile_dir(brain: &str, slot_id: &str) -> PathBuf {
    if slot_id == PRIMARY_SLOT_ID {
        primary_dir(brain)
    } else {
        profiles_dir().join(format!("{brain}__{slot_id}"))
    }
}

/// Breaker-Key pro Slot: `chatgpt/acct-2`.
pub fn slot_breaker_key(brain: &str, slot_id: &str) -> String {
    format!("{brain}/{slot_id}")
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn parse_slot_number(id: &str) -> Option<u32> {
    id.strip_prefix("acct-")?.parse().ok()
}

fn make_slot(brain: &str, n: u32) -> AccountSlot {
    let id = format!("acct-{n}");
    let dir = slot_profile_dir(brain, &id);
    AccountSlot {
        id: id.clone(),
        label: id,
        dir: dir.to_string_lossy().into_owned(),
        logged_in: None,
        email: None,
        cooldown_until: None,
        in_pool: Some(true),
    }
}

/// Slot ist im Run-/Failover-Pool (`None` = ja, Backcompat).
pub fn slot_in_pool(slot: &AccountSlot) -> bool {
    slot.in_pool != Some(false)
}

/// Nur echte Nutzer-Mails — keine UI-Labels, keine Provider-Support-Adressen.
///
/// Verwirft z. B. `support@anthropic.com`, `user@example.com`, „Kontomenü öffnen“.
pub fn plausible_account_email(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("null") {
        return None;
    }
    // Genau eine E-Mail, kein UI-Satz drumherum.
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}$").expect("email regex")
    });
    let m = re.find(s)?;
    if m.as_str().len() != s.len() {
        // Zusätzlicher Text neben der Mail → oft Footer/Chrome, nicht speichern.
        return None;
    }
    let email = m.as_str();
    let lower = email.to_ascii_lowercase();
    let (local, domain) = lower.split_once('@')?;
    let local_base = local.split('+').next().unwrap_or(local);
    // Platzhalter / System-Absender immer verwerfen.
    if matches!(
        local_base,
        "noreply" | "no-reply" | "mailer-daemon" | "user" | "test" | "example" | "demo"
    ) {
        return None;
    }
    const JUNK_DOMAIN: &[&str] = &[
        "example.com",
        "example.org",
        "example.net",
        "test.com",
        "localhost",
        "email.com",
    ];
    if JUNK_DOMAIN
        .iter()
        .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
    {
        return None;
    }
    // Support/Help im Footer der Chat-Oberflächen (claude → support@anthropic.com).
    let provider_support = matches!(
        domain,
        "anthropic.com"
            | "openai.com"
            | "chatgpt.com"
            | "google.com"
            | "microsoft.com"
            | "mistral.ai"
            | "deepseek.com"
            | "moonshot.cn"
            | "qwen.ai"
            | "z.ai"
            | "perplexity.ai"
    );
    if provider_support
        && matches!(
            local_base,
            "support"
                | "help"
                | "privacy"
                | "legal"
                | "abuse"
                | "security"
                | "postmaster"
                | "info"
                | "contact"
                | "admin"
        )
    {
        return None;
    }
    Some(email.to_string())
}

/// Lädt Registry oder migriert: ein Slot `acct-1` auf kanonischem Profil.
pub fn load_or_migrate(brain: &str) -> AccountRegistry {
    let path = registry_path(brain);
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(mut reg) = serde_json::from_str::<AccountRegistry>(&text) {
            ensure_primary_present(brain, &mut reg);
            return reg;
        }
    }
    let reg = AccountRegistry {
        active: PRIMARY_SLOT_ID.to_string(),
        slots: vec![make_slot(brain, 1)],
    };
    let _ = save(brain, &reg);
    reg
}

fn ensure_primary_present(brain: &str, reg: &mut AccountRegistry) {
    if reg.slots.iter().any(|s| s.id == PRIMARY_SLOT_ID) {
        // Dir ggf. an kanonischen Pfad anbinden.
        if let Some(slot) = reg.slots.iter_mut().find(|s| s.id == PRIMARY_SLOT_ID) {
            slot.dir = primary_dir(brain).to_string_lossy().into_owned();
        }
        return;
    }
    reg.slots.insert(0, make_slot(brain, 1));
    if reg.active.is_empty() {
        reg.active = PRIMARY_SLOT_ID.to_string();
    }
}

pub fn save(brain: &str, reg: &AccountRegistry) -> Result<(), String> {
    let dir = accounts_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("accounts dir: {e}"))?;
    let path = registry_path(brain);
    let json = serde_json::to_string_pretty(reg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        fs::write(&path, json).map_err(|e| format!("write registry: {e}"))?;
        let _ = fs::remove_file(tmp);
    }
    Ok(())
}

pub fn set_active(brain: &str, slot_id: &str) -> Result<AccountRegistry, String> {
    let mut reg = load_or_migrate(brain);
    if !reg.slots.iter().any(|s| s.id == slot_id) {
        return Err(format!("unbekannter Slot {slot_id} fuer {brain}"));
    }
    reg.active = slot_id.to_string();
    save(brain, &reg)?;
    Ok(reg)
}

/// Pool-Mitgliedschaft setzen: gelistete Slots `in_pool=true`, übrige `false`.
/// Mindestens ein Slot nötig. Liegt `active` außerhalb, wird der erste Pool-Slot aktiv.
pub fn set_pool_slots(brain: &str, pool_ids: &[String]) -> Result<AccountRegistry, String> {
    if pool_ids.is_empty() {
        return Err(format!(
            "{brain}: mindestens einen Account für den Pool wählen"
        ));
    }
    let mut reg = load_or_migrate(brain);
    let known: std::collections::HashSet<&str> = reg.slots.iter().map(|s| s.id.as_str()).collect();
    for id in pool_ids {
        if !known.contains(id.as_str()) {
            return Err(format!("unbekannter Slot {id} fuer {brain}"));
        }
    }
    let selected: std::collections::HashSet<&str> = pool_ids.iter().map(|s| s.as_str()).collect();
    for slot in &mut reg.slots {
        slot.in_pool = Some(selected.contains(slot.id.as_str()));
    }
    if !selected.contains(reg.active.as_str()) {
        // Bevorzugt eingeloggten Pool-Slot, sonst ersten gewählten.
        let next = reg
            .slots
            .iter()
            .find(|s| selected.contains(s.id.as_str()) && s.logged_in == Some(true))
            .or_else(|| reg.slots.iter().find(|s| selected.contains(s.id.as_str())))
            .map(|s| s.id.clone())
            .ok_or_else(|| format!("{brain}: Pool ohne gültigen Slot"))?;
        reg.active = next;
    }
    save(brain, &reg)?;
    Ok(reg)
}

/// Bevorzugter Pool-Slot: erster eingeloggter ohne Cooldown, sonst erster Pool-Slot.
pub fn preferred_pool_slot(reg: &AccountRegistry) -> Option<&AccountSlot> {
    let pool: Vec<&AccountSlot> = reg
        .slots
        .iter()
        .filter(|s| slot_in_pool(s) && !slot_in_cooldown(s))
        .collect();
    pool.iter()
        .copied()
        .find(|s| s.logged_in == Some(true))
        .or_else(|| pool.first().copied())
}

fn active_usable(slot: &AccountSlot) -> bool {
    slot_in_pool(slot) && !slot_in_cooldown(slot) && slot.logged_in == Some(true)
}

/// Stellt sicher, dass `active` ein nutzbarer Pool-Slot ist
/// (bevorzugt erster eingeloggter).
pub fn ensure_active_in_pool(brain: &str) -> Result<AccountRegistry, String> {
    let reg = load_or_migrate(brain);
    if reg.slots.iter().filter(|s| slot_in_pool(s)).count() == 0 {
        return Err(format!(
            "{brain}: kein Account im Pool — Checkbox vor der Zeile setzen"
        ));
    }
    if reg.active_slot().map(active_usable).unwrap_or(false) {
        return Ok(reg);
    }
    let next = preferred_pool_slot(&reg)
        .map(|s| s.id.clone())
        .ok_or_else(|| format!("{brain}: Pool ohne gültigen Slot"))?;
    if reg.active == next {
        return Ok(reg);
    }
    set_active(brain, &next)
}

/// Aktiven Account-Slot um eins weiter schalten (Rundlauf).
/// Ändert nur `active` in der Registry — keine Profile löschen, kein Cooldown.
pub fn cycle_active(brain: &str) -> Result<(AccountRegistry, String, String), String> {
    let reg = load_or_migrate(brain);
    if reg.slots.len() < 2 {
        return Err(format!(
            "{brain}: nur ein Account-Slot — zuerst + Account anlegen"
        ));
    }
    let from = reg.active.clone();
    let start = reg.slots.iter().position(|s| s.id == from).unwrap_or(0);
    let next = &reg.slots[(start + 1) % reg.slots.len()];
    let to = next.id.clone();
    if to == from {
        return Err(format!("{brain}: kein anderer Slot zum Umschalten"));
    }
    let reg = set_active(brain, &to)?;
    Ok((reg, from, to))
}

pub fn set_logged_in(brain: &str, slot_id: &str, logged_in: bool) -> Result<(), String> {
    set_logged_in_meta(brain, slot_id, logged_in, None)
}

/// Login-Status und optional E-Mail/Label setzen. `email=None` lässt den
/// gespeicherten Wert unverändert; leerer String löscht ihn.
pub fn set_logged_in_meta(
    brain: &str,
    slot_id: &str,
    logged_in: bool,
    email: Option<&str>,
) -> Result<(), String> {
    let mut reg = load_or_migrate(brain);
    let Some(slot) = reg.slots.iter_mut().find(|s| s.id == slot_id) else {
        return Err(format!("unbekannter Slot {slot_id}"));
    };
    slot.logged_in = Some(logged_in);
    if logged_in {
        slot.cooldown_until = None;
    } else {
        slot.email = None;
    }
    if let Some(raw) = email {
        let trimmed = raw.trim();
        slot.email = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    save(brain, &reg)
}

/// Nur E-Mail/Label aktualisieren (nicht-destruktiv, Profile unberührt).
pub fn set_slot_email(brain: &str, slot_id: &str, email: Option<&str>) -> Result<(), String> {
    let mut reg = load_or_migrate(brain);
    let Some(slot) = reg.slots.iter_mut().find(|s| s.id == slot_id) else {
        return Err(format!("unbekannter Slot {slot_id}"));
    };
    slot.email = email
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    save(brain, &reg)
}

pub fn mark_cooldown(brain: &str, slot_id: &str, until_unix: i64) -> Result<(), String> {
    let mut reg = load_or_migrate(brain);
    let Some(slot) = reg.slots.iter_mut().find(|s| s.id == slot_id) else {
        return Err(format!("unbekannter Slot {slot_id}"));
    };
    slot.cooldown_until = Some(until_unix);
    save(brain, &reg)
}

pub fn mark_cooldown_default(brain: &str, slot_id: &str) -> Result<(), String> {
    // Default: hartes Kontingent ~6h (Breaker-Hard), Slot-lokal.
    mark_cooldown(brain, slot_id, now_secs() + 6 * 3600)
}

fn slot_in_cooldown(slot: &AccountSlot) -> bool {
    match slot.cooldown_until {
        Some(until) => until > now_secs(),
        None => false,
    }
}

/// Nächster Pool-Slot nach `after_id` (Rundlauf), der nicht in Cooldown ist.
/// `require_logged_in`: nur `logged_in == Some(true)`.
pub fn next_after<'a>(
    reg: &'a AccountRegistry,
    after_id: &str,
    require_logged_in: bool,
) -> Option<&'a AccountSlot> {
    if reg.slots.is_empty() {
        return None;
    }
    let start = reg.slots.iter().position(|s| s.id == after_id).unwrap_or(0);
    let n = reg.slots.len();
    for i in 1..=n {
        let slot = &reg.slots[(start + i) % n];
        if slot.id == after_id && n == 1 {
            return None;
        }
        if !slot_in_pool(slot) {
            continue;
        }
        if slot_in_cooldown(slot) {
            continue;
        }
        if require_logged_in && slot.logged_in != Some(true) {
            continue;
        }
        if slot.id == after_id {
            continue;
        }
        return Some(slot);
    }
    None
}

/// Aktiven Slot liefern; wenn nicht eingeloggt/Pool/Cooldown → erster eingeloggter
/// Pool-Slot (Listenreihenfolge), sonst erster brauchbarer Pool-Slot.
pub fn resolve_active_profile(brain: &str) -> (AccountRegistry, PathBuf, String) {
    let mut reg = load_or_migrate(brain);
    let active_ok = reg.active_slot().map(active_usable).unwrap_or(false);
    if !active_ok {
        if let Some(best) = preferred_pool_slot(&reg).cloned() {
            if best.id != reg.active {
                reg.active = best.id.clone();
                let _ = save(brain, &reg);
            }
            let dir = PathBuf::from(&best.dir);
            let id = best.id;
            return (reg, dir, id);
        }
    }
    let slot = reg
        .active_slot()
        .cloned()
        .unwrap_or_else(|| make_slot(brain, 1));
    let dir = PathBuf::from(&slot.dir);
    let id = slot.id.clone();
    (reg, dir, id)
}

/// Ersten nicht-eingeloggten Slot öffnen, sonst neuen anhängen.
///
/// Reihenfolge: erster Slot mit `logged_in != Some(true)` (inkl. acct-1 und
/// `None`/leer) → aktiv setzen und zurückgeben. Nur wenn alle Slots grün sind,
/// wird `acct-(max+1)` angelegt. Profile werden nicht gelöscht.
pub fn allocate_or_recycle_slot(brain: &str) -> Result<(AccountRegistry, AccountSlot), String> {
    let mut reg = load_or_migrate(brain);

    if let Some(idx) = reg.slots.iter().position(|s| s.logged_in != Some(true)) {
        let slot_id = reg.slots[idx].id.clone();
        reg.active = slot_id.clone();
        if let Some(s) = reg.slots.iter_mut().find(|s| s.id == slot_id) {
            s.logged_in = None;
            s.cooldown_until = None;
        }
        save(brain, &reg)?;
        let slot = reg.slots[idx].clone();
        return Ok((reg, slot));
    }

    let max_n = reg
        .slots
        .iter()
        .filter_map(|s| parse_slot_number(&s.id))
        .max()
        .unwrap_or(1);
    let next_n = max_n.saturating_add(1).max(2);
    let slot = make_slot(brain, next_n);
    if let Some(parent) = Path::new(&slot.dir).parent() {
        fs::create_dir_all(parent).map_err(|e| format!("profil parent: {e}"))?;
    }
    fs::create_dir_all(&slot.dir).map_err(|e| format!("profil dir: {e}"))?;
    reg.active = slot.id.clone();
    reg.slots.push(slot.clone());
    save(brain, &reg)?;
    Ok((reg, slot))
}

/// Failover-Kandidat: naechster eingeloggter Slot nach aktivem, sonst Err.
pub fn failover_candidate(brain: &str) -> Result<(String, PathBuf), String> {
    let reg = load_or_migrate(brain);
    let from = reg.active.clone();
    let Some(next) = next_after(&reg, &from, true) else {
        // Fallback: jeder Slot ohne Cooldown (ausser aktiv), auch wenn Login unbekannt.
        let Some(next) = next_after(&reg, &from, false) else {
            return Err(format!(
                "keine Alternativ-Accounts fuer {brain} (aktiv={from})"
            ));
        };
        return Ok((next.id.clone(), PathBuf::from(&next.dir)));
    };
    Ok((next.id.clone(), PathBuf::from(&next.dir)))
}

/// Slot-Failover verbuchen: Cooldown auf from, active=to, Meta-Log.
pub fn apply_failover(brain: &str, from_slot: &str, to_slot: &str, reason: &str) -> String {
    let _ = mark_cooldown_default(brain, from_slot);
    let _ = set_active(brain, to_slot);
    crate::circuit_breaker::record_failure(&slot_breaker_key(brain, from_slot), reason);
    // Brain-Breaker nicht hart oeffnen, solange Alternativen existieren.
    crate::circuit_breaker::clear(brain);

    let log_path = crate::session_log::current_log_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(kein Session-Log aktiv)".to_string());
    let note = format!(
        "Stoerung: Kontingent/Block auf {brain}/{from_slot} — umgeschaltet auf {to_slot}. Session-Log: {log_path}"
    );
    crate::session_log::append_meta(
        "account_failover",
        serde_json::json!({
            "brain": brain,
            "from": from_slot,
            "to": to_slot,
            "reason": reason,
            "log_path": log_path,
            "note": note,
        }),
    );
    note
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_NS: AtomicU64 = AtomicU64::new(0);

    fn test_brain() -> String {
        // Zeitstempel: Temp-Registry ueberlebt Prozessstarts; Counter allein reicht nicht.
        let n = TEST_NS.fetch_add(1, Ordering::SeqCst);
        let t = now_secs();
        let brain = format!("tbrain{t}_{n}");
        let _ = fs::remove_file(registry_path(&brain));
        brain
    }

    #[test]
    fn migrate_creates_primary() {
        let brain = test_brain();
        let reg = load_or_migrate(&brain);
        assert_eq!(reg.active, PRIMARY_SLOT_ID);
        assert_eq!(reg.slots.len(), 1);
        assert!(reg.slots[0].dir.ends_with(&brain) || reg.slots[0].dir.contains(&brain));
    }

    #[test]
    fn allocate_prefers_empty_primary_then_logged_out_then_append() {
        let brain = test_brain();
        // acct-1 existiert, logged_in=None → + öffnet acct-1, legt keinen 2. an.
        let (_reg, first) = allocate_or_recycle_slot(&brain).unwrap();
        assert_eq!(first.id, "acct-1", "erster leerer Slot zuerst");

        set_logged_in(&brain, "acct-1", true).unwrap();
        let (_reg, s2) = allocate_or_recycle_slot(&brain).unwrap();
        assert_eq!(s2.id, "acct-2");
        assert!(s2.dir.contains("__acct-2"));

        // 5/6-Fall: alle außer letztem grün → + öffnet den leeren Slot.
        set_logged_in(&brain, "acct-2", true).unwrap();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 3));
        reg.slots.push(make_slot(&brain, 4));
        reg.slots.push(make_slot(&brain, 5));
        reg.slots.push(make_slot(&brain, 6));
        for s in &mut reg.slots {
            if s.id != "acct-6" {
                s.logged_in = Some(true);
            } else {
                s.logged_in = None;
            }
        }
        save(&brain, &reg).unwrap();
        let (_reg, empty) = allocate_or_recycle_slot(&brain).unwrap();
        assert_eq!(empty.id, "acct-6", "erster leerer Slot, kein acct-7");

        set_logged_in(&brain, "acct-6", true).unwrap();
        let (_reg, s7) = allocate_or_recycle_slot(&brain).unwrap();
        assert_eq!(s7.id, "acct-7", "alle grün → neuer Slot");

        set_logged_in(&brain, "acct-1", false).unwrap();
        let (_reg, recycled) = allocate_or_recycle_slot(&brain).unwrap();
        assert_eq!(
            recycled.id, "acct-1",
            "ausgeloggter Primary wird angesprochen"
        );
    }

    #[test]
    fn set_logged_in_meta_stores_email() {
        let brain = test_brain();
        let _ = load_or_migrate(&brain);
        set_logged_in_meta(&brain, "acct-1", true, Some("a@b.example")).unwrap();
        let reg = load_or_migrate(&brain);
        assert_eq!(
            reg.slot("acct-1").unwrap().email.as_deref(),
            Some("a@b.example")
        );
        set_logged_in(&brain, "acct-1", false).unwrap();
        let reg = load_or_migrate(&brain);
        assert!(reg.slot("acct-1").unwrap().email.is_none());
    }

    #[test]
    fn next_after_round_robin_skips_cooldown() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots.push(make_slot(&brain, 3));
        for s in &mut reg.slots {
            s.logged_in = Some(true);
        }
        reg.slots[1].cooldown_until = Some(now_secs() + 3600);
        save(&brain, &reg).unwrap();
        let reg = load_or_migrate(&brain);
        let next = next_after(&reg, "acct-1", true).unwrap();
        assert_eq!(next.id, "acct-3");
    }

    #[test]
    fn next_after_skips_out_of_pool() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots.push(make_slot(&brain, 3));
        for s in &mut reg.slots {
            s.logged_in = Some(true);
        }
        reg.slots[1].in_pool = Some(false);
        save(&brain, &reg).unwrap();
        let reg = load_or_migrate(&brain);
        let next = next_after(&reg, "acct-1", true).unwrap();
        assert_eq!(next.id, "acct-3");
    }

    #[test]
    fn set_pool_slots_persists_and_moves_active() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots.push(make_slot(&brain, 3));
        reg.active = "acct-1".into();
        save(&brain, &reg).unwrap();

        let reg = set_pool_slots(&brain, &["acct-2".into(), "acct-3".into()]).unwrap();
        assert_eq!(reg.slot("acct-1").unwrap().in_pool, Some(false));
        assert_eq!(reg.slot("acct-2").unwrap().in_pool, Some(true));
        assert_eq!(reg.slot("acct-3").unwrap().in_pool, Some(true));
        assert_eq!(reg.active, "acct-2");

        let err = set_pool_slots(&brain, &[]).unwrap_err();
        assert!(err.contains("mindestens"));
    }

    #[test]
    fn plausible_account_email_rejects_support_and_ui() {
        assert_eq!(
            plausible_account_email("support@anthropic.com"),
            None,
            "claude-Footer"
        );
        assert_eq!(plausible_account_email("user@example.com"), None);
        assert_eq!(plausible_account_email("Kontomenü öffnen"), None);
        assert_eq!(plausible_account_email("noreply@openai.com"), None);
        assert_eq!(
            plausible_account_email("krenzalexander89@gmail.com").as_deref(),
            Some("krenzalexander89@gmail.com")
        );
        assert_eq!(
            plausible_account_email("  alice@company.io  ").as_deref(),
            Some("alice@company.io")
        );
    }

    #[test]
    fn resolve_prefers_first_logged_in_over_primary() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots.push(make_slot(&brain, 3));
        reg.slots[0].logged_in = Some(false);
        reg.slots[1].logged_in = Some(true);
        reg.slots[2].logged_in = Some(true);
        reg.active = "acct-1".into();
        save(&brain, &reg).unwrap();

        let (reg, _dir, id) = resolve_active_profile(&brain);
        assert_eq!(id, "acct-2", "erster eingeloggter Pool-Slot, nicht acct-1");
        assert_eq!(reg.active, "acct-2");

        // active bereits eingeloggt → bleiben.
        set_active(&brain, "acct-3").unwrap();
        let (_reg, _dir, id) = resolve_active_profile(&brain);
        assert_eq!(id, "acct-3");
    }

    #[test]
    fn cycle_active_round_robin_keeps_slots() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.active = "acct-1".into();
        save(&brain, &reg).unwrap();

        let (reg, from, to) = cycle_active(&brain).unwrap();
        assert_eq!(from, "acct-1");
        assert_eq!(to, "acct-2");
        assert_eq!(reg.active, "acct-2");
        assert_eq!(reg.slots.len(), 2, "Profile/Slots bleiben");

        let (reg, from, to) = cycle_active(&brain).unwrap();
        assert_eq!(from, "acct-2");
        assert_eq!(to, "acct-1");
        assert_eq!(reg.active, "acct-1");
        assert_eq!(reg.slots.len(), 2);
    }

    #[test]
    fn cycle_active_errors_with_single_slot() {
        let brain = test_brain();
        let _ = load_or_migrate(&brain);
        let err = cycle_active(&brain).unwrap_err();
        assert!(err.contains("nur ein Account-Slot"));
    }

    #[test]
    fn failover_candidate_and_apply() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots[0].logged_in = Some(true);
        reg.slots[1].logged_in = Some(true);
        reg.active = "acct-1".into();
        save(&brain, &reg).unwrap();

        let (to_id, _dir) = failover_candidate(&brain).unwrap();
        assert_eq!(to_id, "acct-2");
        let note = apply_failover(&brain, "acct-1", "acct-2", "rate_limit");
        assert!(note.contains("acct-1"));
        assert!(note.contains("acct-2"));
        assert!(note.contains("Session-Log"));
        let reg = load_or_migrate(&brain);
        assert_eq!(reg.active, "acct-2");
        assert!(reg.slot("acct-1").unwrap().cooldown_until.is_some());
    }
}
