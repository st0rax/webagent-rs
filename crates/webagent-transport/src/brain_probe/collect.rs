//! Browser-backed collect / probe helpers.

use crate::page_driver::{PageDriver, Result};

use super::classify::{classify, classify_composer};
use super::scripts::PROBE_SCRIPT;
use super::types::{Candidate, Proposal};

/// Faehrt die Analyse gegen eine offene Seite.
///
/// Der Browser-Teil ist absichtlich duenn: einsammeln und deuten lassen. So
/// bleibt die Logik im testbaren Teil.
///
/// Kein Timeout-Parameter an dieser Stelle: weder [`collect`] noch
/// ``PageDriver::evaluate`` nehmen eine `Duration` entgegen, also gibt es
/// hier nichts, das gegen `Duration::ZERO` zu validieren oder auf 30 Sekunden
/// zu begrenzen waere. Sobald ein Timeout-Parameter an dieser Stelle
/// entsteht, gehoert genau diese Pruefung hierher.
pub fn probe(driver: &mut dyn PageDriver) -> Result<Vec<Proposal>> {
    Ok(classify(&collect(driver)?))
}

/// Sammelt nur ein, ohne zu deuten.
///
/// Getrennt von [`probe`], weil der Befehl auch die Rohzahl der gefundenen
/// Bedienelemente braucht: „0 Vorschlaege" heisst etwas voellig anderes, je
/// nachdem ob die Seite 0 oder 200 Elemente hatte. Ohne diese Zahl kann man
/// einen Messfehler nicht von einem Ergebnis unterscheiden.
pub fn collect(driver: &mut dyn PageDriver) -> Result<Vec<Candidate>> {
    let raw = driver.evaluate(PROBE_SCRIPT)?;
    Ok(serde_json::from_value(raw).unwrap_or_default())
}

/// Identitaet eines Kandidaten fuer den Zwei-Abzug-Vergleich.
///
/// Bei Icon-only-Oberflaechen (deepseek: Dutzende `div[role=button]` mit
/// identischer Klasse, ohne Label, Text, id oder title) ist die Position im
/// Viewport das Einzige, was zwei sonst identische Elemente unterscheidet —
/// deshalb Lage UND Groesse, nicht etwa die Klasse.
pub(crate) fn stop_diff_key(c: &Candidate) -> (String, i32, i32, i32, i32) {
    (c.tag.clone(), c.x, c.y, c.w, c.h)
}

/// Der Ertrag der Stop-Discovery: die Elemente, die nur **waehrend** der
/// Generierung da waren oder sich an gleicher Stelle verwandelt haben.
///
/// Der Stop-Knopf traegt bei manchen Oberflaechen kein unterscheidendes
/// Attribut und ist statisch nicht findbar — wohl aber an seiner *zeitlichen*
/// Signatur: er ist da, solange die Antwort laeuft, und verschwindet danach.
/// ``WebBrainBackend::probe_stop_by_disappearance`` macht zwei Abzuege und
/// reicht sie hierher; unter den Rueckgaeben muss der Stop-Knopf sein.
///
/// Zwei Muster:
/// - **Verschwinden**: ein Element, das waehrend der Generierung sichtbar war
///   und danach an gleicher Stelle (Lage + Groesse) nicht mehr existiert.
/// - **Verwandlung**: viele Oberflaechen benutzen EIN Element, das zwischen
///   „senden" und „stoppen" wechselt — dann bleibt die Stelle, aber Klasse,
///   `aria-label` oder `title` aendern sich.
pub fn stop_diff_candidates(during: &[Candidate], after: &[Candidate]) -> Vec<Candidate> {
    use std::collections::HashSet;

    let after_keys: HashSet<_> = after
        .iter()
        .filter(|c| c.visible)
        .map(stop_diff_key)
        .collect();
    let mut candidates: Vec<_> = during
        .iter()
        .filter(|c| c.visible && !after_keys.contains(&stop_diff_key(c)))
        .cloned()
        .collect();

    for d in during.iter().filter(|c| c.visible) {
        if let Some(a) = after.iter().find(|a| a.visible && a.x == d.x && a.y == d.y) {
            if a.class != d.class || a.aria_label != d.aria_label || a.title != d.title {
                candidates.push(d.clone());
            }
        }
    }
    candidates
}

/// Verlangt die Seite eine Anmeldung?
///
/// Wichtig fuer die Ehrlichkeit des Befehls: eine Anmeldemaske hat auch Knoepfe
/// und Textfelder, also liefert die Analyse dort *irgendwelche* Vorschlaege.
/// Ohne diese Pruefung meldet `probe` einen Erfolg, wo es in Wahrheit die
/// falsche Seite vermessen hat. Es wird nur erkannt und gemeldet — nie
/// angemeldet.
pub fn looks_like_login(candidates: &[Candidate], url: &str) -> bool {
    const IN_URL: &[&str] = &["/login", "/signin", "/sign-in", "/auth", "accounts.google"];
    if IN_URL.iter().any(|n| url.to_lowercase().contains(n)) {
        return true;
    }
    // Ein Passwortfeld ist der eindeutigste Marker; das PROBE_SCRIPT sammelt
    // aber nur `input[type=text]`. Also ueber die Beschriftungen gehen — und
    // zwar streng: ein blosser „Anmelden"-Knopf steht auch neben einem voll
    // bedienbaren Gast-Chat (perplexity). Erst wenn KEIN Eingabefeld fuer eine
    // Nachricht da ist, ist die Anmeldung wirklich der einzige Weg weiter.
    const LOGIN_WORDS: &[&str] = &[
        "log in",
        "login",
        "sign in",
        "anmelden",
        "einloggen",
        "passwort",
        "password",
    ];
    let has_login = candidates
        .iter()
        .filter(|c| c.visible)
        .any(|c| LOGIN_WORDS.iter().any(|w| c.haystack().contains(w)));
    has_login && classify_composer(candidates).is_none()
}
