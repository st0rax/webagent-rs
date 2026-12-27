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

/// Serialisiert Zugriffe auf die globale `email_order`.
///
/// Die Order-Datei ist pro Testprozess geteilt (`data_dir()/accounts` in Test
/// mode). Ohne Lock koennen parallele Tests die Datei zwischen Schreiben und
/// Lesen ersetzen; ein Test dann eine andere Mailanzahl sehen (Flaky).
static EMAIL_ORDER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
        // Google Workspace / Docs Sample-Accounts (Claude-OAuth-Müll).
        "workspacesamples.dev",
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
            | "venice.ai"
            | "perplexity.ai"
            | "muse.ai"
            | "meta.com"
            | "facebook.com"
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
    // Atomar: Temp-Datei schreiben, fsync, dann plattformgerechtes Replace
    // (kein nicht-atomarer Fallback mehr, der partielle Registry sichtbar macht).
    crate::pool_state::atomic_write(&path, json.as_bytes())
        .map_err(|e| format!("write registry: {e}"))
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
    // Pin gehoert zum alten Slot — auf dem neuen Konto leitet `/c/<fremde-id>`
    // auf Landing/Login um (wirkt wie kaputtes Profil).
    crate::session_log::pin_agent_conversation(None);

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

// --- Globale E-Mail → account-N Reihenfolge ---------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct EmailOrderFile {
    #[serde(default)]
    emails: Vec<String>,
}

fn email_order_path() -> PathBuf {
    accounts_dir().join("email_order.json")
}

/// Kanonische Reihenfolge der Nutzer-Mails (account-1 = Index 0).
/// Junk (z. B. `workspacesamples.dev`) wird verworfen; Datei bei Drift bereinigt.
pub fn load_email_order() -> Vec<String> {
    let path = email_order_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(file) = serde_json::from_str::<EmailOrderFile>(&text) {
            let raw_len = file.emails.len();
            let cleaned = normalize_email_list(file.emails);
            if cleaned.len() != raw_len {
                let _ = save_email_order(&cleaned);
            }
            return cleaned;
        }
    }
    Vec::new()
}

fn normalize_email_list(emails: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in emails {
        let Some(e) = plausible_account_email(&raw) else {
            continue;
        };
        let key = e.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(e);
        }
    }
    out
}

pub fn save_email_order(emails: &[String]) -> Result<(), String> {
    let _guard = EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_email_order_unlocked(emails)
}

fn save_email_order_unlocked(emails: &[String]) -> Result<(), String> {
    let emails = normalize_email_list(emails.to_vec());
    let dir = accounts_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("accounts dir: {e}"))?;
    let path = email_order_path();
    let file = EmailOrderFile { emails };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    crate::pool_state::atomic_write(&path, text.as_bytes())
        .map_err(|e| format!("email_order schreiben: {e}"))
}

/// Bekannte Mails in die globale Ordnung aufnehmen (bestehende Positionen bleiben).
pub fn upsert_email_order<'a, I>(emails: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = &'a str>,
{
    let _guard = EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    upsert_email_order_unlocked(emails)
}

fn upsert_email_order_unlocked<'a, I>(emails: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut order = load_email_order();
    if order.is_empty() {
        order = seed_email_order_from_brains();
    }
    let mut seen: std::collections::HashSet<String> =
        order.iter().map(|e| e.to_ascii_lowercase()).collect();
    for raw in emails {
        let Some(e) = plausible_account_email(raw) else {
            continue;
        };
        let key = e.to_ascii_lowercase();
        if seen.insert(key) {
            order.push(e);
        }
    }
    save_email_order_unlocked(&order)?;
    Ok(order)
}

/// Seed: nur ChatGPT-Slot-Reihenfolge (kanonisch). Andere Brains/Orphans
/// erweitern die Ordnung nicht — sonst entstehen Löcher (Claude 5/7).
pub fn seed_email_order_from_brains() -> Vec<String> {
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let reg = load_or_migrate("chatgpt");
    let mut slots = reg.slots.clone();
    slots.sort_by_key(|s| parse_slot_number(&s.id).unwrap_or(u32::MAX));
    for s in slots {
        let Some(e) = s.email.as_deref().and_then(plausible_account_email) else {
            continue;
        };
        let key = e.to_ascii_lowercase();
        if seen.insert(key) {
            order.push(e);
        }
    }
    order
}

/// Alle Brains mit Registry-Datei unter `accounts/*.json` (ohne email_order).
pub fn list_account_brains() -> Vec<String> {
    let dir = accounts_dir();
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    for ent in entries.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem == "email_order" || stem.starts_with('.') {
            continue;
        }
        out.push(stem.to_string());
    }
    out.sort();
    out
}

/// 1-basierter Anzeige-Index für eine Mail in der globalen Ordnung.
pub fn email_order_index(email: &str) -> Option<u32> {
    let _guard = EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let want = plausible_account_email(email)?.to_ascii_lowercase();
    load_email_order()
        .into_iter()
        .position(|e| e.eq_ignore_ascii_case(&want))
        .map(|i| (i + 1) as u32)
}

/// Fehlende/Müll-Mails bereinigen und aus `email_order` nach Slot-Nummer füllen.
///
/// `acct-N` ↔ `email_order[N-1]` — gleiche Nummer, gleiche Mail über alle Brains.
/// Nur eingeloggte Slots ohne plausible Mail (DOM oft leer: deepseek/kimi/…).
pub fn fill_missing_emails_from_order(brain: &str) -> Result<usize, String> {
    let _guard = EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    fill_missing_emails_from_order_unlocked(brain)
}

fn fill_missing_emails_from_order_unlocked(brain: &str) -> Result<usize, String> {
    let order = load_email_order();
    let mut reg = load_or_migrate(brain);
    let mut changed = 0usize;
    for slot in reg.slots.iter_mut() {
        if let Some(raw) = slot.email.clone() {
            if plausible_account_email(&raw).is_none() {
                slot.email = None;
                changed += 1;
            }
        }
        if slot.logged_in != Some(true) {
            continue;
        }
        if slot
            .email
            .as_deref()
            .and_then(plausible_account_email)
            .is_some()
        {
            continue;
        }
        if order.is_empty() {
            continue;
        }
        let Some(n) = parse_slot_number(&slot.id) else {
            continue;
        };
        let idx = (n as usize).saturating_sub(1);
        let Some(email) = order.get(idx) else {
            continue;
        };
        slot.email = Some(email.clone());
        changed += 1;
    }
    if changed > 0 {
        save(brain, &reg)?;
    }
    Ok(changed)
}

/// Alle Registries: Junk weg, fehlende Mails aus `email_order` setzen.
pub fn fill_missing_emails_all_brains() -> Result<(Vec<String>, usize), String> {
    // Ordnung ohne Junk persistieren (z. B. gduser@workspacesamples.dev).
    let cleaned = load_email_order();
    if !cleaned.is_empty() {
        save_email_order(&cleaned)?;
    }
    let mut touched = Vec::new();
    let mut total = 0usize;
    for brain in list_account_brains() {
        let n = fill_missing_emails_from_order(&brain)?;
        if n > 0 {
            touched.push(brain);
            total += n;
        }
    }
    Ok((touched, total))
}

/// Profile eines Brains physisch so umhängen, dass `acct-N` der N-ten Mail
/// in `email_order` entspricht.
///
/// - Nur Mails, die **auf diesem Brain** existieren und in der Ordnung stehen.
/// - Fehlende Ordnungs-Mails erzeugen **keine** leeren Zwischen-Slots mehr
///   (früher: Claude 5/7 mit Löchern, weil `gduser` Ordnungsindex 7 erzwang).
/// - Orphan-Mails (nicht in der Ordnung) wandern in freie Löcher, ohne neue
///   Slots jenseits von `max(bestehende, höchste belegte Ordnungsposition)`.
pub fn align_brain_to_email_order(brain: &str) -> Result<usize, String> {
    let mut order = load_email_order();
    if order.is_empty() {
        order = seed_email_order_from_brains();
        if !order.is_empty() {
            save_email_order(&order)?;
        }
    }
    if order.is_empty() {
        return Ok(0);
    }

    let mut reg = load_or_migrate(brain);
    let mut by_email: std::collections::HashMap<String, AccountSlot> =
        std::collections::HashMap::new();
    for s in &reg.slots {
        if let Some(e) = s.email.as_deref().and_then(plausible_account_email) {
            by_email.insert(e.to_ascii_lowercase(), s.clone());
        }
    }
    if by_email.is_empty() {
        return Ok(0);
    }

    // (target_n, email_display, source_slot) — nur vorhandene Ordnungs-Mails.
    let mut planned: Vec<(u32, String, AccountSlot)> = Vec::new();
    let mut ordered_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, em) in order.iter().enumerate() {
        let key = em.to_ascii_lowercase();
        if let Some(src) = by_email.get(&key) {
            planned.push(((i + 1) as u32, em.clone(), src.clone()));
            ordered_keys.insert(key);
        }
    }

    // Orphans → freie Löcher (Slots die keine Ordnungs-Zielnummer sind).
    let mut occupied: std::collections::HashSet<u32> = planned.iter().map(|(n, _, _)| *n).collect();
    let mut orphans: Vec<AccountSlot> = by_email
        .iter()
        .filter(|(k, _)| !ordered_keys.contains(*k))
        .map(|(_, s)| s.clone())
        .collect();
    orphans.sort_by(|a, b| {
        parse_slot_number(&a.id)
            .unwrap_or(u32::MAX)
            .cmp(&parse_slot_number(&b.id).unwrap_or(u32::MAX))
    });

    let existing_max = reg
        .slots
        .iter()
        .filter_map(|s| parse_slot_number(&s.id))
        .max()
        .unwrap_or(0);
    let order_max = planned.iter().map(|(n, _, _)| *n).max().unwrap_or(0);
    // Nicht über die höchste belegte Ordnungsposition / bestehende Slots hinaus
    // wachsen — Orphans füllen Löcher innerhalb dieses Rahmens.
    let frame = existing_max.max(order_max).max(1);

    for orphan in orphans {
        let mut placed = false;
        for n in 1..=frame {
            if occupied.contains(&n) {
                continue;
            }
            planned.push((n, orphan.email.clone().unwrap_or_default(), orphan.clone()));
            occupied.insert(n);
            placed = true;
            break;
        }
        if !placed {
            // Kein Loch: Slot behalten (eigene Nummer), nicht expandieren.
            if let Some(n) = parse_slot_number(&orphan.id) {
                if !occupied.contains(&n) {
                    planned.push((n, orphan.email.clone().unwrap_or_default(), orphan.clone()));
                    occupied.insert(n);
                }
            }
        }
    }

    if planned.is_empty() {
        return Ok(0);
    }

    let max_n = planned.iter().map(|(n, _, _)| *n).max().unwrap_or(0);
    while reg.slots.len() < max_n as usize {
        let n = (reg.slots.len() + 1) as u32;
        reg.slots.push(make_slot(brain, n));
    }

    let active_email = reg
        .slot(&reg.active)
        .and_then(|s| s.email.as_deref())
        .and_then(plausible_account_email)
        .map(|e| e.to_ascii_lowercase());

    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut moved_from: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (n, _em, src) in &planned {
        let target_id = format!("acct-{n}");
        let to = slot_profile_dir(brain, &target_id);
        let from = PathBuf::from(&src.dir);
        if from != to {
            moves.push((from.clone(), to));
            moved_from.insert(src.id.clone());
        }
    }

    if !moves.is_empty() {
        relocate_profile_dirs(brain, &moves)?;
    }

    let target_ids: std::collections::HashSet<String> = planned
        .iter()
        .map(|(n, _, _)| format!("acct-{n}"))
        .collect();
    for (n, em, src) in &planned {
        let id = format!("acct-{n}");
        let dir = slot_profile_dir(brain, &id);
        if let Some(slot) = reg.slots.iter_mut().find(|s| s.id == id) {
            slot.email = if em.trim().is_empty() {
                src.email.clone()
            } else {
                Some(em.clone())
            };
            slot.logged_in = src.logged_in;
            slot.in_pool = src.in_pool;
            slot.cooldown_until = src.cooldown_until;
            slot.dir = dir.to_string_lossy().into_owned();
            slot.label = id.clone();
        }
    }

    // Überzählige Slots (z.B. acct-7 nach fehlgeschlagenem Expand) entfernen,
    // wenn leer und jenseits der belegten Ziele.
    let keep_max = target_ids
        .iter()
        .filter_map(|id| parse_slot_number(id))
        .max()
        .unwrap_or(1);
    reg.slots.retain(|s| {
        let n = parse_slot_number(&s.id).unwrap_or(0);
        if n == 0 || n <= keep_max {
            return true;
        }
        // Nur droppen wenn kein Login/Mail mehr.
        s.logged_in != Some(true) && s.email.is_none()
    });

    for slot in &mut reg.slots {
        if target_ids.contains(&slot.id) {
            continue;
        }
        if moved_from.contains(&slot.id) {
            slot.email = None;
            slot.logged_in = Some(false);
            slot.cooldown_until = None;
        }
        slot.dir = slot_profile_dir(brain, &slot.id)
            .to_string_lossy()
            .into_owned();
    }

    if let Some(ae) = active_email {
        if let Some((n, _, _)) = planned.iter().find(|(_, e, _)| e.eq_ignore_ascii_case(&ae)) {
            reg.active = format!("acct-{n}");
        }
    }

    save(brain, &reg)?;
    crate::session_log::append_meta(
        "account_align",
        serde_json::json!({
            "brain": brain,
            "moved": moves.len(),
            "matched": planned.len(),
            "active": reg.active,
        }),
    );
    Ok(planned.len())
}

fn relocate_profile_dirs(brain: &str, moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    let stamp = now_secs();
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, (from, to)) in moves.iter().enumerate() {
        if from == to {
            continue;
        }
        let tmp = profiles_dir().join(format!(".align-tmp-{brain}-{stamp}-{i}"));
        if from.exists() {
            fs::rename(from, &tmp)
                .map_err(|e| format!("{brain}: Profil {} → temp: {e}", from.display()))?;
        }
        staged.push((tmp, to.clone()));
    }
    for (tmp, to) in &staged {
        if to.exists() {
            let name = to.file_name().and_then(|s| s.to_str()).unwrap_or("parked");
            let park = profiles_dir().join(format!(".align-park-{brain}-{stamp}-{name}"));
            fs::rename(to, &park)
                .map_err(|e| format!("{brain}: Profil {} parken: {e}", to.display()))?;
        }
        if tmp.exists() {
            fs::rename(tmp, to).map_err(|e| format!("{brain}: temp → {}: {e}", to.display()))?;
        } else {
            fs::create_dir_all(to)
                .map_err(|e| format!("{brain}: leeres Profil {}: {e}", to.display()))?;
        }
    }
    Ok(())
}

/// Alle Brains an `email_order` ausrichten. Gibt Summe der gematchten Slots zurück.
pub fn align_all_brains_to_email_order() -> Result<(Vec<String>, usize), String> {
    let mut order = load_email_order();
    if order.is_empty() {
        order = seed_email_order_from_brains();
        if !order.is_empty() {
            save_email_order(&order)?;
        }
    }
    let mut touched = Vec::new();
    let mut total = 0usize;
    for brain in list_account_brains() {
        let n = align_brain_to_email_order(&brain)?;
        if n > 0 {
            touched.push(brain);
            total += n;
        }
    }
    Ok((touched, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    static TEST_NS: AtomicU64 = AtomicU64::new(0);
    // email_order.json ist prozessglobal. Ohne Lock ueberschreiben parallele
    // Tests die Mail-Reihenfolge gegenseitig (flaky "junk clear + fill").
    static EMAIL_ORDER_LOCK: Mutex<()> = Mutex::new(());

    fn email_order_guard() -> std::sync::MutexGuard<'static, ()> {
        EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn test_brain() -> String {
        // Zeitstempel: Temp-Registry ueberlebt Prozessstarts; Counter allein reicht nicht.
        let n = TEST_NS.fetch_add(1, Ordering::SeqCst);
        let t = now_secs();
        let brain = format!("tbrain{t}_{n}");
        let _ = fs::remove_file(registry_path(&brain));
        brain
    }

    #[test]
    fn save_ist_atomar_und_hinterlaesst_keine_temp_dateien() {
        let brain = test_brain();
        let mut reg = load_or_migrate(&brain);
        reg.active = PRIMARY_SLOT_ID.to_string();
        save(&brain, &reg).unwrap();
        save(&brain, &reg).unwrap();

        let loaded = load_or_migrate(&brain);
        assert_eq!(loaded.active, reg.active);
        assert_eq!(loaded.slots.len(), reg.slots.len());
        assert!(serde_json::from_str::<serde_json::Value>(
            &fs::read_to_string(registry_path(&brain)).unwrap()
        )
        .is_ok());

        let leftovers: Vec<_> = fs::read_dir(accounts_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(&brain) && n != &format!("{brain}.json"))
            .collect();
        assert!(leftovers.is_empty(), "Temp-Reste: {leftovers:?}");
        let _ = fs::remove_file(registry_path(&brain));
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
        assert_eq!(
            plausible_account_email("support@muse.ai"),
            None,
            "muse-Footer"
        );
        assert_eq!(
            plausible_account_email("help@meta.com"),
            None,
            "meta-Footer"
        );
        assert_eq!(plausible_account_email("user@example.com"), None);
        assert_eq!(plausible_account_email("Kontomenü öffnen"), None);
        assert_eq!(plausible_account_email("noreply@openai.com"), None);
        assert_eq!(
            plausible_account_email("gduser1@workspacesamples.dev"),
            None,
            "Google sample junk"
        );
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
    fn fill_missing_emails_from_order_labels_logged_in_slots() {
        // Pro-Test-Datenordner: die globale email_order/Registry ist pro
        // Testprozess geteilt; der eigene Ordner isoliert die Sequenz von
        // parallelen Tests. Der Lock bleibt fuer Serialisierung.
        let base = std::env::temp_dir().join(format!(
            "webagent_t1108_{}_{}",
            std::process::id(),
            TEST_NS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        crate::config::with_test_data_dir(base, || {
            let _email_order_guard = EMAIL_ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            save_email_order_unlocked(&[
                "alice@gmail.com".into(),
                "bob@gmail.com".into(),
                "carol@gmail.com".into(),
            ])
            .unwrap();
            let brain = test_brain();
            let mut reg = load_or_migrate(&brain);
            reg.slots.clear();
            for n in 1..=3 {
                let mut s = make_slot(&brain, n);
                s.logged_in = Some(true);
                if n == 2 {
                    s.email = Some("gduser1@workspacesamples.dev".into());
                }
                reg.slots.push(s);
            }
            // acct-3 logged out → keine Inventur-Mail.
            reg.slots[2].logged_in = Some(false);
            save(&brain, &reg).unwrap();

            let n = fill_missing_emails_from_order_unlocked(&brain).unwrap();
            assert!(n >= 2, "junk clear + fill");
            let reg = load_or_migrate(&brain);
            assert_eq!(
                reg.slot("acct-1").unwrap().email.as_deref(),
                Some("alice@gmail.com")
            );
            assert_eq!(
                reg.slot("acct-2").unwrap().email.as_deref(),
                Some("bob@gmail.com"),
                "junk ersetzt"
            );
            assert!(
                reg.slot("acct-3").unwrap().email.is_none(),
                "logged_out bleibt leer"
            );
            let _ = fs::remove_file(email_order_path());
        })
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

    #[test]
    fn upsert_email_order_keeps_existing_positions() {
        let _g = email_order_guard();
        let _ = fs::remove_file(email_order_path());
        save_email_order(&["alpha@gmail.com".into(), "beta@gmail.com".into()]).unwrap();
        let order = upsert_email_order(["beta@gmail.com", "gamma@gmail.com"]).unwrap();
        assert_eq!(
            order,
            vec![
                "alpha@gmail.com".to_string(),
                "beta@gmail.com".to_string(),
                "gamma@gmail.com".to_string(),
            ]
        );
        assert_eq!(email_order_index("gamma@gmail.com"), Some(3));
        let _ = fs::remove_file(email_order_path());
    }

    #[test]
    fn align_orphan_fills_hole_not_extra_slot() {
        let _g = email_order_guard();
        let _ = fs::remove_file(email_order_path());
        let brain = test_brain();
        // Ordnung hat 3 Mails; Brain hat nur zwei davon + Orphan.
        save_email_order(&[
            "alice@gmail.com".into(),
            "bob@gmail.com".into(),
            "carol@gmail.com".into(),
        ])
        .unwrap();

        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        reg.slots.push(make_slot(&brain, 3));
        reg.slots[0].email = Some("bob@gmail.com".into());
        reg.slots[0].logged_in = Some(true);
        reg.slots[1].email = Some("dave@gmail.com".into()); // orphan
        reg.slots[1].logged_in = Some(true);
        reg.slots[2].email = Some("alice@gmail.com".into());
        reg.slots[2].logged_in = Some(true);
        save(&brain, &reg).unwrap();

        for n in 1..=3u32 {
            let d = slot_profile_dir(&brain, &format!("acct-{n}"));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("marker.txt"), format!("n{n}")).unwrap();
        }

        let n = align_brain_to_email_order(&brain).unwrap();
        assert!(n >= 3);
        let reg = load_or_migrate(&brain);
        assert_eq!(reg.slots.len(), 3, "kein acct-4 für Orphan");
        assert_eq!(
            reg.slot("acct-1").unwrap().email.as_deref(),
            Some("alice@gmail.com")
        );
        assert_eq!(
            reg.slot("acct-2").unwrap().email.as_deref(),
            Some("bob@gmail.com")
        );
        assert_eq!(
            reg.slot("acct-3").unwrap().email.as_deref(),
            Some("dave@gmail.com"),
            "Orphan füllt Loch (carol fehlt)"
        );

        for n in 1..=3u32 {
            let _ = fs::remove_dir_all(slot_profile_dir(&brain, &format!("acct-{n}")));
        }
        let _ = fs::remove_file(registry_path(&brain));
        let _ = fs::remove_file(email_order_path());
    }

    #[test]
    fn align_brain_swaps_dirs_to_match_email_order() {
        let _g = email_order_guard();
        let _ = fs::remove_file(email_order_path());
        let brain = test_brain();
        save_email_order(&["alice@gmail.com".into(), "bob@gmail.com".into()]).unwrap();

        let mut reg = load_or_migrate(&brain);
        reg.slots.push(make_slot(&brain, 2));
        // Vertauscht gegenüber der Ordnung.
        reg.slots[0].email = Some("bob@gmail.com".into());
        reg.slots[0].logged_in = Some(true);
        reg.slots[1].email = Some("alice@gmail.com".into());
        reg.slots[1].logged_in = Some(true);
        reg.active = "acct-1".into();
        save(&brain, &reg).unwrap();

        let d1 = slot_profile_dir(&brain, "acct-1");
        let d2 = slot_profile_dir(&brain, "acct-2");
        let _ = fs::remove_dir_all(&d1);
        let _ = fs::remove_dir_all(&d2);
        fs::create_dir_all(&d1).unwrap();
        fs::create_dir_all(&d2).unwrap();
        fs::write(d1.join("marker.txt"), b"bob").unwrap();
        fs::write(d2.join("marker.txt"), b"alice").unwrap();

        let n = align_brain_to_email_order(&brain).unwrap();
        assert_eq!(n, 2);

        let reg = load_or_migrate(&brain);
        assert_eq!(
            reg.slot("acct-1").unwrap().email.as_deref(),
            Some("alice@gmail.com")
        );
        assert_eq!(
            reg.slot("acct-2").unwrap().email.as_deref(),
            Some("bob@gmail.com")
        );
        assert_eq!(reg.active, "acct-2", "active folgt der Mail (war bob)");
        assert_eq!(fs::read_to_string(d1.join("marker.txt")).unwrap(), "alice");
        assert_eq!(fs::read_to_string(d2.join("marker.txt")).unwrap(), "bob");

        let _ = fs::remove_dir_all(&d1);
        let _ = fs::remove_dir_all(&d2);
        let _ = fs::remove_file(registry_path(&brain));
        let _ = fs::remove_file(email_order_path());
    }
}
