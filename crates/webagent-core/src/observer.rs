//! observer — Zuverlässige Antworterkennung (plattformreine Teile).
//!
//! Die DOM-abhängige `ResponseObserver.wait_for_response`-Logik wird später
//! als Trait am Browser-Rand implementiert.

use regex::Regex;
use std::sync::OnceLock;

/// Klassifikation eines Stream-Snapshots relativ zum vorherigen.
///
/// Der Controller/Relay konsumieren wachsende Antwort-Snapshots. Damit dabei
/// nichts verloren geht, wird jeder neue Snapshot gegeneinander abgeglichen:
/// - `AppendDelta("…")` wenn der neue Text ein **echtes Präfix-Wachstum** ist
///   (länger, vorheriges ist Präfix) — der Zuwachs ist das Delta.
/// - `Replace { previous, next }` wenn der Text revidiert wurde (nicht Präfix,
///   kürzer, gleiche Länge, oder kompletter Sprung) — statt den alten Text
///   still zu verlieren, wird beides geführt.
/// - `Identical` wenn sich nichts geändert hat (Konsumenten deduplizieren).
///
/// Gepufferte Ausgabe (Sprung von leer auf die fertige Antwort) ist kein
/// echtes Streaming: sie fällt unter `Replace` bzw. `AppendDelta` vom leeren
/// Text, wird aber nie als „mehrere Deltas" gezählt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamDelta {
    AppendDelta { addition: String },
    Replace { previous: String, next: String },
    Identical,
}

/// Klassifiziert ein neues Antwort-Snapshot gegenüber dem vorherigen.
///
/// Unicode-sicher (zeichenbasiert), nie verlustbehaftet: `Replace` trägt beide
/// Seiten. Ein leerer `previous` mit neuem Text ist ein `AppendDelta` vom
/// Leertext — die erste echte Antwort ist aber noch kein Beweis für
/// inkrementelles Streaming (siehe [`StreamDelta`]).
pub fn classify_stream_delta(previous: &str, next: &str) -> StreamDelta {
    if previous == next {
        return StreamDelta::Identical;
    }
    if previous.is_empty() {
        return StreamDelta::AppendDelta {
            addition: next.to_string(),
        };
    }
    if next.starts_with(previous) && next.len() > previous.len() {
        let addition = next[previous.len()..].to_string();
        return StreamDelta::AppendDelta { addition };
    }
    StreamDelta::Replace {
        previous: previous.to_string(),
        next: next.to_string(),
    }
}

/// Regex für transiente UI-Status-Labels (Denke nach, Thinking, etc.).
fn transient_status_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // EN + DE Claude-UI Labels (T-301 live: laeuft, Tuefteln, Dachte N s nach).
        Regex::new(
            r"(?i)^(?:denke\s+nach|thinking(?:\s*\.\.\.)?(?:\s+skip)?|reasoning|ueberlege|überlege|思考|generating|loading|skip|thought\s*process|läuft|laeuft|tüfteln|tuefteln|dachte\s+\d+\s*s\s+nach)\s*[.….]*$"
        )
        .unwrap()
    })
}

/// Claude-DE Statuszeilen, die kein ^…$-Vollmatch sind (z.B. "Vorbereiten …").
fn claude_ui_status_line_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:läuft|laeuft|tüfteln|tuefteln)\s*[.….]*$|^dachte\s+\d+\s*s\s+nach\s*[.….]*$|^vorbereiten\b"
        )
        .unwrap()
    })
}

/// Regex für reine Zeitanzeigen (z.B. "11:05").
fn clock_only_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^\d{1,2}:\d{2}(?:\s*uhr)?$").unwrap())
}

/// Regex für Limit-/Quota-Meldungen in einer Web-UI.
fn limit_response_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:usage\s+limit|message\s+limit|rate\s+limit|nachrichtenlimit|nachrichten\s+vorerst\s+aufgebraucht|weitere\s+nachrichten\s+werden|limit\s+reached|too\s+many\s+messages|quota\s+exceeded|keine\s+kostenlosen|free\s+messages?\s+(?:used|left|remaining)|you\s+have\s+reached|used\s+up\s+your\s+messages|daily\s+limit|conversation\s+limit|out\s+of\s+(?:free\s+)?messages|send\s+limit)"
        )
        .unwrap()
    })
}

/// Obergrenze, bis zu der ein Text überhaupt ein Statuslabel sein kann.
/// Fließtext dieser Länge gibt es praktisch nicht; alles Längere ist Inhalt.
const STATUS_LABEL_MAX_CHARS: usize = 60;

/// True, wenn der Text aus **einem einzigen, mehrfach wiederholten** Wort
/// besteht, das wie ein Gerundium aussieht ("Weighing Weighing").
///
/// Claudes Denk-Anzeige rotiert durch einen offenen Wortschatz — real
/// beobachtet: Crystallizing, Triangulating, Weighing. Eine feste Vokabelliste
/// (wie [`transient_status_regex`]) holt das nie ein; deshalb prüft diese
/// Funktion die **Form** statt der Vokabel. Das DOM liefert das Label doppelt
/// (Label + aria-Kopie), und genau diese Wiederholung ist das verlässliche
/// Signal: eine echte Antwort besteht nie aus demselben Wort zweimal.
/// Ein einzelnes Wort bleibt bewusst erlaubt, damit eine legitime
/// Einwortantwort ("Running") nicht verschluckt wird.
fn is_repeated_gerund_label(normalized: &str) -> bool {
    if normalized.chars().count() > STATUS_LABEL_MAX_CHARS {
        return false;
    }
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.len() < 2 || tokens.len() > 4 {
        return false;
    }
    let first = tokens[0];
    if first.chars().count() < 5 || !first.chars().all(|c| c.is_alphabetic()) {
        return false;
    }
    if !first.to_ascii_lowercase().ends_with("ing") {
        return false;
    }
    tokens.iter().all(|t| t.eq_ignore_ascii_case(first))
}

/// True, wenn ein kurzer Text ein Zeichen aus der Unicode-Private-Use-Area
/// enthält. Solche Glyphen stammen aus Icon-Fonts der Oberfläche (Claudes
/// Denk-Anzeige trug U+E027) und kommen in echtem Antworttext nicht vor.
fn has_private_use_glyph(normalized: &str) -> bool {
    normalized.chars().count() <= STATUS_LABEL_MAX_CHARS
        && normalized
            .chars()
            .any(|c| matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD))
}

/// Entfernt eine doppelt vorangestellte Kopfzeile aus dem Antworttext.
///
/// Claude rendert die Zusammenfassung seines Denkvorgangs in denselben
/// Container wie die Antwort, und das DOM liefert sie doppelt:
///
/// ```text
/// Synthesized technical criteria for resilient selectors
///
/// Synthesized technical criteria for resilient selectors
/// Robuste Web-Automatisierung braucht ...
/// ```
///
/// Die unmittelbare Wiederholung ist das Erkennungsmerkmal — ein echter Text
/// beginnt nicht mit derselben Zeile zweimal. Beide Kopien fallen weg, denn
/// die Zeile gehört zum Denkvorgang, nicht zur Antwort. Bleibt danach nichts
/// übrig, wird nichts entfernt: lieber verunreinigt als leer.
pub fn strip_repeated_lead_line(text: &str) -> String {
    // Glyph-bereinigt vergleichen: die Oberflaeche haengt an die erste Kopie
    // ein Icon-Zeichen aus der Private-Use-Area (real: U+E027), an die zweite
    // nicht. Ein roher Vergleich haelt die beiden dann faelschlich fuer
    // verschieden und laesst die Kopfzeile stehen.
    let key = |l: &str| -> String {
        l.chars()
            .filter(
                |c| !matches!(*c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD),
            )
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut lines = text.lines();
    let head = match lines.by_ref().find(|l| !key(l).is_empty()) {
        Some(h) => key(h),
        None => return text.to_string(),
    };
    // Kopfzeilen sind kurz; ein wiederholter Absatz waere Inhalt.
    if head.chars().count() > 120 {
        return text.to_string();
    }
    let rest: Vec<&str> = lines.collect();
    let next_idx = match rest.iter().position(|l| !key(l).is_empty()) {
        Some(i) => i,
        None => return text.to_string(),
    };
    if key(rest[next_idx]) != head {
        return text.to_string();
    }
    let tail = rest[next_idx + 1..].join("\n");
    if tail.trim().is_empty() {
        return text.to_string();
    }
    tail.trim_start_matches('\n').to_string()
}

/// True when the snapshot is pure meta-reasoning about the user request
/// (Kimi CoT panel scraped as the answer). Observed live 2026-09-05/06:
/// `The user wants me to reply with exactly the token "STREAM_OK"...`
/// — STREAM_OK never appeared. Keep waiting instead of finishing on CoT.
///
/// Live reproof 2026-09-06b also leaked the incomplete prefix `The user` as
/// the first SSE delta. Treat known CoT openers and their prefixes as chrome
/// until a non-meta answer appears.
pub fn is_reasoning_echo_text(text: &str) -> bool {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let normalized = normalized.trim();
    if normalized.is_empty() {
        return false;
    }
    let lower = normalized.to_ascii_lowercase();
    let lead = [
        "the user wants",
        "the user asked",
        "the user has ",
        "the user is asking",
        "the user's request",
        "der benutzer ",
        "der nutzer ",
    ];

    // Incomplete stream chunks must not become deltas. Require a real CoT
    // opener stem (`the user` / DE) — never bare `the`.
    if is_incomplete_reasoning_echo_prefix(&lower) {
        return true;
    }

    if !lead.iter().any(|m| lower.starts_with(m)) {
        return false;
    }
    let meta = [
        "i should",
        "i must",
        "i will reply",
        "i will respond",
        "nothing else",
        "exact token",
        "exactly the token",
        "exactly \"",
        "exactly '",
        "this is a very simple",
        "this is a simple",
        "this is a straightforward",
        "ich sollte",
        "ich muss",
        "keine weiteren",
    ];
    meta.iter().any(|m| lower.contains(m))
}

fn is_incomplete_reasoning_echo_prefix(lower: &str) -> bool {
    // Growing SSE chunks toward Kimi CoT: "T" / "The" / "The user" / "The user wants…".
    // Match only while `lower` is still a *prefix* of a known opener (so
    // "The answer…" escapes as soon as it diverges from "the user…").
    const OPENERS: &[&str] = &[
        "the user",
        "the user's",
        "the user wants",
        "the user asked",
        "the user has ",
        "the user is asking",
        "the user's request",
        "der benutzer",
        "der benutzer ",
        "der nutzer",
        "der nutzer ",
    ];
    if lower.is_empty() {
        return false;
    }
    if OPENERS.iter().any(|opener| opener.starts_with(lower)) {
        return true;
    }
    // Past the opener stem but still a short CoT continuation (<48).
    let stem_ok = lower.starts_with("the user")
        || lower.starts_with("der benutzer")
        || lower.starts_with("der nutzer");
    stem_ok && lower.chars().count() < 48
}

/// Drop leading meta-reasoning paragraphs when a later answer block exists.
fn strip_leading_reasoning_echo(text: &str) -> String {
    let paras: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if paras.len() >= 2 {
        let mut start = 0usize;
        while start < paras.len().saturating_sub(1) && is_reasoning_echo_text(paras[start]) {
            start += 1;
        }
        if start > 0 {
            return paras[start..].join("\n\n");
        }
    }

    // Status-line filtering may collapse blank lines to a single \n. Then treat a
    // short final line as the answer when the lead is pure CoT echo.
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() >= 2 {
        let last = lines[lines.len() - 1];
        if last.chars().count() <= 64 && !is_reasoning_echo_text(last) {
            let lead = lines[..lines.len() - 1].join(" ");
            if is_reasoning_echo_text(&lead) {
                return last.to_string();
            }
        }
    }
    text.to_string()
}

/// True für UI-Fortschritts-Labels, die keine echten Modellantworten sind.
pub fn is_transient_response_text(text: &str) -> bool {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let normalized = normalized.trim();

    if normalized.is_empty() {
        return true;
    }

    if clock_only_regex().is_match(normalized) {
        return true;
    }

    if has_private_use_glyph(normalized) {
        return true;
    }

    if is_repeated_gerund_label(normalized) {
        return true;
    }

    transient_status_regex().is_match(normalized)
}

/// True wenn die Web-UI eine Usage/Rate-Limit-Banner statt einer Antwort zeigt.
pub fn is_limit_response_text(text: &str) -> bool {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let normalized = normalized.trim();

    if normalized.is_empty() {
        return false;
    }

    limit_response_regex().is_match(normalized)
}

fn is_chat_status_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return true;
    }
    if is_transient_response_text(trimmed) {
        return true;
    }
    // Private-Use-only Zeile (Icon), auch wenn laengerer Kontext drumherum fehlt.
    if trimmed.chars().all(|c| {
        matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
            || c.is_whitespace()
    }) {
        return true;
    }
    trimmed.chars().count() <= STATUS_LABEL_MAX_CHARS
        && claude_ui_status_line_regex().is_match(trimmed)
}

/// DOM-Snapshot → reiner Chat-Antworttext (ohne Thinking/Status).
///
/// Claude live liefert Ersatz-Snapshots mit Statuszeilen (`läuft`, `Tüfteln`,
/// `Vorbereiten …`, `Dachte N s nach`, Private-Use-Glyphs). Leer → kein
/// TextDelta.
pub fn chat_answer_text(raw: &str) -> String {
    let stripped = strip_repeated_lead_line(raw);
    // Keep blank lines so paragraph breaks survive (needed to separate Kimi CoT
    // from a later answer token). Only non-empty status/chrome lines are dropped.
    let kept: Vec<&str> = stripped
        .lines()
        .filter(|line| line.trim().is_empty() || !is_chat_status_line(line))
        .collect();
    let cleaned = kept.join("\n");
    let cleaned = strip_leading_reasoning_echo(cleaned.trim());
    let cleaned = cleaned.trim();
    if cleaned.is_empty() || is_transient_response_text(cleaned) || is_reasoning_echo_text(cleaned)
    {
        return String::new();
    }
    cleaned.to_string()
}

/// T-950: von der Anbieteroberflaeche an eine Antwort gehaengte
/// Quellenhinweise. Solche Hinweise belegen einen Abruf ausserhalb des
/// Client-Transkripts und müssen im brain_score sichtbar werden.
///
/// Erkannt werden nur **ausdruecklich markierte** Hinweise (`Quelle:`,
/// `Quellen:`, `Sources:` …) samt folgender Eintraege. Ein blosses Erwaehnen
/// von "GitHub" im Fliesstext ist kein Beleg und wird nicht geraten. Keine
/// inhaltliche Veränderung des Antworttexts — die Hinweise werden nur
/// protokolliert.
pub fn source_hints(text: &str) -> Vec<String> {
    const LABELS: &[&str] = &[
        "quelle",
        "quellen",
        "source",
        "sources",
        "referenz",
        "referenzen",
        "reference",
        "references",
    ];
    let mut hints: Vec<String> = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('#').trim();
        let (label_raw, rest) = match trimmed.split_once(':').or_else(|| trimmed.split_once('：'))
        {
            Some(parts) => parts,
            None => (trimmed, ""),
        };
        let label = label_raw.trim().to_lowercase();
        if LABELS.contains(&label.as_str()) {
            in_section = true;
            push_source_hint(&mut hints, rest);
            continue;
        }
        if !in_section || trimmed.is_empty() {
            continue;
        }
        // Fettgedruckte Zwischenueberschriften ohne URL sind kein Quelleneintrag.
        if trimmed.starts_with("**") && trimmed.ends_with("**") && !trimmed.contains("http") {
            continue;
        }
        push_source_hint(&mut hints, trimmed);
        if hints.len() >= 12 {
            break;
        }
    }
    hints
}

fn push_source_hint(out: &mut Vec<String>, value: &str) {
    let hint = value.trim().trim_end_matches('.').trim();
    if hint.is_empty() || out.iter().any(|existing| existing == hint) {
        return;
    }
    out.push(hint.chars().take(200).collect());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t950_erkannter_quellenhinweis_aus_live_antwort() {
        // Woertlicher Schlusssatz des live reproduzierten chatgpt-Turns
        // `T950S-160D2F43` (oeffentliche Rust-README per Provider-Websuche).
        let answer = "Rust ist speichersicher.\n\nQuelle: Offizielle Rust-README.md auf GitHub.";
        assert_eq!(
            source_hints(answer),
            vec!["Offizielle Rust-README.md auf GitHub".to_string()]
        );
    }

    #[test]
    fn t950_quellenabschnitt_liefert_eintraege_ohne_fliesstext_raten() {
        let answer = "Antwort.\n\nSources:\n- https://example.org/a\n- https://example.org/b\n";
        let hints = source_hints(answer);
        assert!(hints.iter().any(|h| h.contains("https://example.org/a")));
        assert!(hints.iter().any(|h| h.contains("https://example.org/b")));

        // Blosse Erwaehnung ohne Markierung ist kein Quellenhinweis.
        assert!(source_hints("Ich habe GitHub erwaehnt.").is_empty());
    }

    #[test]
    fn pruefwachstum_ergibt_append_delta_unicode_sicher() {
        // Unicode: Zeichengrenzen durften nie aufgeschnitten werden.
        let d = classify_stream_delta("Hallo ", "Hallo 😀 Welt");
        assert_eq!(
            d,
            StreamDelta::AppendDelta {
                addition: "😀 Welt".to_string()
            }
        );
    }

    #[test]
    fn identischer_snapshot_ist_kein_duplikat() {
        assert_eq!(
            classify_stream_delta("Antwort", "Antwort"),
            StreamDelta::Identical
        );
    }

    #[test]
    fn revision_verliert_keinen_text() {
        let d = classify_stream_delta("abc", "zxy");
        match d {
            StreamDelta::Replace { previous, next } => {
                assert_eq!(previous, "abc");
                assert_eq!(next, "zxy");
            }
            other => panic!("erwartet Replace, kam {other:?}"),
        }
    }

    #[test]
    fn nicht_praefix_aber_verlaengert_ist_replace() {
        // "abc" -> "abcxyz" IST Praefixwachstum. Nicht-Praefix bedeutet Sprung:
        // z.B. "abz" -> "xyzabc". Auch kuerzer und gleich lang sind Replace.
        let d = classify_stream_delta("abz", "xyzabc");
        assert!(matches!(d, StreamDelta::Replace { .. }));
        let d2 = classify_stream_delta("wort", "wo");
        assert!(matches!(d2, StreamDelta::Replace { .. }));
        let d3 = classify_stream_delta("aaaa", "AAÄ");
        assert!(matches!(d3, StreamDelta::Replace { .. }));
    }

    #[test]
    fn leertext_delta_ist_append_nicht_replace() {
        let d = classify_stream_delta("", "erste Antwort");
        assert_eq!(
            d,
            StreamDelta::AppendDelta {
                addition: "erste Antwort".to_string()
            }
        );
    }

    #[test]
    fn gleiche_laenge_aber_praefix_ist_identisch_wenn_exakt_gleich() {
        // Nur exakt gleich gilt als Identical — gleiche Laenge mit Abweichung
        // ist eine Revision.
        assert!(matches!(
            classify_stream_delta("abc", "abd"),
            StreamDelta::Replace { .. }
        ));
    }

    #[test]
    fn duplicated_thinking_headline_is_stripped_from_answer() {
        // Real beobachtet am 2026-07-27 nach dem Warte-Fix: die Antwort kam,
        // trug aber Claudes Denk-Ueberschrift doppelt vor sich her.
        let raw = "Synthesized technical criteria for resilient selectors\n\nSynthesized technical criteria for resilient selectors\nRobuste Selektoren brauchen drei Dinge.";
        assert_eq!(
            strip_repeated_lead_line(raw),
            "Robuste Selektoren brauchen drei Dinge."
        );
    }

    #[test]
    fn strips_exact_string_observed_from_relay() {
        // 1:1 aus der relay-Ausgabe vom 2026-07-27 (Leerzeile auch NACH dem Paar).
        let raw = "Synthesized drei Robustheitskriterien für Web-Selektoren\n\nSynthesized drei Robustheitskriterien für Web-Selektoren\n\nAntwortsprache: Deutsch.";
        assert_eq!(strip_repeated_lead_line(raw), "Antwortsprache: Deutsch.");
    }

    #[test]
    fn strips_pair_even_when_only_one_copy_carries_the_icon_glyph() {
        // Die Oberflaeche haengt den Icon-Glyph nur an die erste Kopie. Roh
        // verglichen sind die Zeilen dann verschieden — und die Kopfzeile blieb
        // stehen, obwohl beide Auslesepfade schon bereinigt waren.
        let raw =
            "\u{E027}Synthesized drei Kriterien\n\nSynthesized drei Kriterien\n\nAntwort hier.";
        assert_eq!(strip_repeated_lead_line(raw), "Antwort hier.");
    }

    #[test]
    fn strip_repeated_lead_line_leaves_normal_text_alone() {
        for s in [
            "Robuste Selektoren brauchen drei Dinge.",
            "Erste Zeile\nZweite Zeile\nErste Zeile", // Wiederholung nicht unmittelbar
            "",
            "Nur eine Zeile",
        ] {
            assert_eq!(
                strip_repeated_lead_line(s),
                s,
                "unveraendert erwartet: {s:?}"
            );
        }
    }

    #[test]
    fn strip_repeated_lead_line_never_empties_the_answer() {
        // Wenn nach dem Abschneiden nichts bliebe, ist die Wiederholung der
        // Inhalt — dann lieber verunreinigt als leer zurueckgeben.
        let raw = "Ja\n\nJa";
        assert_eq!(strip_repeated_lead_line(raw), raw);
    }

    #[test]
    fn rotating_thinking_labels_are_transient() {
        // Real am 2026-07-27 ueber `relay` beobachtet: der
        // Harness lieferte diese als fertige Antwort mit ok=true zurueck.
        // Eine Vokabelliste haette sie nie gefangen — das Wort rotiert.
        for s in [
            "Weighing\n\nWeighing",
            "Crystallizing\n\nCrystallizing",
            "Triangulating\n\nTriangulating",
            "Pondering Pondering",
        ] {
            assert!(
                is_transient_response_text(s),
                "Denk-Anzeige als Antwort durchgelassen: {s:?}"
            );
        }
    }

    #[test]
    fn real_answers_are_not_mistaken_for_thinking_labels() {
        for s in [
            "Testwort",
            "Running",               // Einwort-Gerundium bleibt gueltig
            "Running the tests now", // verschiedene Woerter
            "Ja",
            "Weighing the options carefully against each other",
            "42",
        ] {
            assert!(
                !is_transient_response_text(s),
                "echte Antwort faelschlich als Denk-Anzeige verworfen: {s:?}"
            );
        }
    }

    #[test]
    fn private_use_glyphs_mark_ui_chrome_not_content() {
        // Claudes Denk-Anzeige trug U+E027 aus einer Icon-Font.
        assert!(is_transient_response_text("\u{E027} Crystallizing"));
        assert!(is_transient_response_text("\u{E027}"));
        // In langem Fliesstext ist ein solches Zeichen kein Statuslabel.
        let long = format!("{} {}", "wort ".repeat(40), "\u{E027}");
        assert!(!is_transient_response_text(&long));
    }

    #[test]
    fn test_transient_progress_labels_are_not_final_responses() {
        let cases = vec![
            "",
            "   ",
            "Denke nach…",
            "Denke nach...",
            "Thinking…",
            "Thinking...",
            "Thinking... Skip",
            "11:05",
            "9:32",
            "reasoning",
            "Überlege …",
            "Skip",
            "skip",
            "Thought Process",
            "thought process",
        ];

        for text in cases {
            assert!(
                is_transient_response_text(text),
                "Expected '{}' to be transient",
                text
            );
        }
    }

    #[test]
    fn test_real_response_text_is_not_transient() {
        let cases = vec![
            r#"{"protocol":"webagent/1","actions":[]}"#,
            "Thinking\nHere is the actual answer",
            "Denke nach: Ergebnis liegt vor",
            "Eine normale Antwort",
        ];

        for text in cases {
            assert!(
                !is_transient_response_text(text),
                "Expected '{}' to NOT be transient",
                text
            );
        }
    }

    #[test]
    fn test_limit_messages_are_detected() {
        let cases = vec![
            "You have reached your usage limit for today.",
            "Message limit reached. Try again later.",
            "Nachrichtenlimit erreicht",
            "Sie haben Ihre Nachrichten vorerst aufgebraucht. Weitere Nachrichten werden um 16:42 freigeschaltet.",
            "Rate limit exceeded",
        ];

        for text in cases {
            assert!(
                is_limit_response_text(text),
                "Expected '{}' to be a limit message",
                text
            );
        }
    }

    #[test]
    fn test_non_limit_responses_are_not_limits() {
        let cases = vec![
            "METHODOLOGY:C REASON:Balanced mix.",
            "The counter is 8.",
            "Thinking\nHere is the actual answer",
        ];

        for text in cases {
            assert!(
                !is_limit_response_text(text),
                "Expected '{}' to NOT be a limit message",
                text
            );
        }
    }

    #[test]
    fn german_claude_status_labels_are_transient() {
        for s in [
            "läuft",
            "Tüfteln",
            "Dachte 2 s nach",
            "Dachte 10 s nach",
            "\u{E02A}",
        ] {
            assert!(
                is_transient_response_text(s) || is_chat_status_line(s),
                "DE-Status nicht erkannt: {s:?}"
            );
        }
        assert!(is_chat_status_line(
            "Vorbereiten einer einzelnen kurzen Antwort auf Deutsch"
        ));
    }

    #[test]
    fn chat_answer_text_strips_live_t301_status_and_keeps_ping() {
        assert_eq!(chat_answer_text("läuft\nTüfteln"), "");
        assert_eq!(
            chat_answer_text(
                "läuft\n\u{E02A}\nVorbereiten einer einzelnen kurzen Antwort auf Deutsch"
            ),
            ""
        );
        assert_eq!(
            chat_answer_text("Dachte 2 s nach\n\u{E02A}\nDachte 2 s nach\n\nPING"),
            "PING"
        );
        assert_eq!(chat_answer_text("PING"), "PING");
        assert_eq!(chat_answer_text("Dachte 2 s nach\n\nPING"), "PING");
    }

    #[test]
    fn live_t501_stream_chrome_is_not_answer_content() {
        // Honest 0/3 proofs 2026-09-06 on feature/T-501-stream-kimi-mistral-zai.
        assert_eq!(chat_answer_text("Thinking..."), "");
        assert_eq!(chat_answer_text("14:28"), "");
        assert_eq!(chat_answer_text("3:58"), "");
        assert_eq!(chat_answer_text("14:28 Uhr"), "");
        // Attachment answer acceptance (mistral): wall-clock chrome must never
        // count as RED/success — same filter as stream deltas.
        assert_eq!(chat_answer_text("4:01"), "");
        assert!(is_transient_response_text("4:01"));
        assert_eq!(chat_answer_text("RED"), "RED");
        let kimi_cot = "The user wants me to reply with exactly the token \"STREAM_OK\" and nothing else. This is a very simple request. I should not add any extra text, markdown formatting, or explanations. Just the exact token.";
        assert!(is_reasoning_echo_text(kimi_cot));
        assert_eq!(chat_answer_text(kimi_cot), "");
    }

    #[test]
    fn kimi_reasoning_echo_before_answer_is_stripped() {
        let raw = "The user wants me to reply with exactly the token \"STREAM_OK\" and nothing else. This is a very simple request. I should not add any extra text.\n\nSTREAM_OK";
        assert_eq!(chat_answer_text(raw), "STREAM_OK");
    }

    #[test]
    fn real_user_facing_prose_is_not_reasoning_echo() {
        let ok =
            "The user wants coffee nearby. Here are three quiet cafes within walking distance.";
        assert!(!is_reasoning_echo_text(ok));
        assert_eq!(chat_answer_text(ok), ok);
        assert_eq!(chat_answer_text("STREAM_OK"), "STREAM_OK");
    }

    /// Live 2026-09-06b: joined == "The user" (first SSE deltas before full CoT).
    #[test]
    fn kimi_incomplete_cot_prefix_the_user_is_chrome() {
        for s in [
            "The",
            "The u",
            "The user",
            "the user",
            "The user wants",
            "The user wants me",
            "The user asked",
        ] {
            assert!(
                is_reasoning_echo_text(s),
                "incomplete CoT prefix must be chrome: {s:?}"
            );
            assert_eq!(chat_answer_text(s), "", "must not emit SSE delta for {s:?}");
        }
        // Must not over-match ordinary prose that merely starts with "The ".
        assert!(!is_reasoning_echo_text("The answer is STREAM_OK"));
        assert_eq!(
            chat_answer_text("The answer is STREAM_OK"),
            "The answer is STREAM_OK"
        );
    }
}
