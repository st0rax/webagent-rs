//! chat / stop_generation / new_chat Sequenz in einer Sitzung.

use std::time::{Duration, Instant};

use webagent_core::brain::BrainBackend;
use webagent_core::capability::Capability;
use webagent_core::capability_proof::ProofOutcome;

use super::super::WebBrainBackend;
use super::navigation::new_chat_outcome;
use super::{
    cap_by_key, has_sel, hash_for, measure, resolve_fallback, Trace, VerifyResult,
    BLOCK_POLL_EVERY, POLL_INTERVAL_MS, STABLE_DONE_SECS, STOP_CONFIRM_SECS,
};

/// Die Generierungs-Sequenz: Probe senden → eigener Poll mit Dreier-ODER →
/// Stop-Beweis → zuletzt `new_chat`. Schreibt Belege für `chat`,
/// `stop_generation` und `new_chat` aus EINEM Lauf.
///
/// Ablauf im Detail:
///
/// 0. Hygiene, **unbewertet**: ist der Verlauf nicht leer (`assistant_count > 0`),
///    einmal `new_chat` klicken. Die Wurzel-URLs sind normalerweise schon der
///    neue Chat; das greift nur, wenn eine Oberfläche das letzte Gespräch
///    wiederherstellt.
/// 1. `send(probe)` liefert die Baseline; ein `Err` ist ein chat-Failed
///    (Absenden ist die Fähigkeit, nicht ihr Umfeld).
/// 2. EIGENER Poll (nicht `wait_response` — dessen Phase 2 wartet bis zur
///    Vollständigkeit, dann wäre nichts mehr zu stoppen):
///    `probe_generation` in einem CDP-Roundtrip, Dreier-ODER wie `wait_response`
///    (`count > baseline || (has_stop && stop) || text != baseline_text`).
/// 3. Stop sichtbar → `click_first("stop_button")` → weg UND Text wächst nicht
///    weiter → `stop_generation` Passed. Nie sichtbar → Failed (toter
///    Selektor). War sichtbar, aber der Klick blieb wirkungslos → Unreachable.
/// 4. **Zuletzt** `new_chat`: jetzt existiert eine Konversation, die man
///    verlassen kann. Urteil über [`new_chat_outcome`] aus URL-Wechsel ODER
///    geleertem Verlauf.
///
/// Die Reihenfolge ist nicht beliebig: `new_chat` stand ursprünglich an
/// Position 1 und scheiterte am 2026-08-09 bei 8 von 8 Brains, weil die Sitzung
/// auf `brain_url` startet — das IST bereits der neue Chat, es gab nichts zu
/// verlassen.
pub(crate) fn generation_sequence(
    backend: &mut WebBrainBackend,
    targets: &[&Capability],
    probe: &str,
) -> Vec<VerifyResult> {
    let mut results = Vec::new();
    let do_new_chat = targets.iter().any(|c| c.key == "new_chat");
    let do_chat = targets.iter().any(|c| c.key == "chat");
    let do_stop = targets.iter().any(|c| c.key == "stop_generation");
    let tr = Trace::new();
    tr.step("generation_sequence start");

    // --- Hygiene: frischer Thread, aber UNBEWERTET ---
    //
    // Die Wurzel-URLs sind bereits der neue Chat (`claude.ai/new`,
    // `chatgpt.com/`, …), die Sitzung startet also normalerweise leer. Stellt
    // eine Oberflaeche doch das letzte Gespraech wieder her, laege die Probe
    // mitten im echten Verlauf des Nutzers — dann einmal `new_chat` klicken.
    //
    // Dieser Klick ist ausdruecklich KEIN Beleg: an dieser Stelle gaebe es
    // nichts zu verlassen, und genau daran ist der Beleg am 2026-08-09 bei 8
    // von 8 Brains gescheitert. Belegt wird `new_chat` am Ende der Sequenz,
    // wenn eine Konversation mit eigener URL existiert (§5).
    if backend.assistant_count() > 0 {
        tr.step("hygiene: Verlauf nicht leer, neuer Chat");
        let _ = backend.new_chat();
        tr.step("hygiene: new_chat geklickt");
    }

    // --- chat + stop_generation ---
    let cap_chat = cap_by_key(targets, "chat");
    let cap_stop = cap_by_key(targets, "stop_generation");
    let chat_driveable = cap_chat
        .map(|c| has_sel(&backend.selectors, c.needs))
        .unwrap_or(false);
    let stop_driveable = cap_stop
        .map(|_| !backend.sel("stop_button").is_empty())
        .unwrap_or(false);
    if do_chat && !chat_driveable {
        return results; // chat bleibt Quest — ohne chat kein Stop-Lauf
    }
    // `new_chat` haengt seit der Umstellung an der Probe: ohne Konversation
    // gibt es nichts zu verlassen. Also laeuft die Sequenz auch dann, wenn nur
    // `--cap new_chat` angefordert wurde — dieselbe Abhaengigkeitsregel wie bei
    // `Induced`/`stop_generation` (§8). Belege werden trotzdem nur fuer das
    // Angeforderte geschrieben.
    //
    // Fehlt der Selektor, bleibt `new_chat` eine Quest: dann darf hier auch
    // keine Probe laufen, sonst kostet ein nicht fahrbarer Beleg ein Kontingent.
    let new_chat_driveable = do_new_chat
        && cap_by_key(targets, "new_chat")
            .map(|c| has_sel(&backend.selectors, c.needs))
            .unwrap_or(false);
    if !do_chat && !do_stop && !new_chat_driveable {
        return results; // nichts mehr zu tun
    }

    let start = Instant::now();
    tr.step("Probe wird gesendet");
    let baseline = match backend.send(probe) {
        Ok(b) => b,
        Err(e) => {
            // Nur berichten, was angefordert wurde: laeuft die Sequenz allein
            // wegen `--cap new_chat`, gehoert hier kein chat-Record hin.
            if do_chat {
                let hash = cap_chat.map(|c| hash_for(backend, c)).unwrap_or(0);
                let winner =
                    cap_chat.and_then(|c| resolve_fallback(backend, c.needs).map(|(w, _)| w));
                let m = measure(
                    "chat",
                    String::new(),
                    String::new(),
                    false,
                    format!("send fehlgeschlagen: {e}"),
                    winner,
                );
                results.push(VerifyResult::new(m, ProofOutcome::Failed, hash, start));
            }
            return results;
        }
    };
    tr.step("Probe gesendet (baseline gesetzt), Poll startet");

    // Selektor-Literale einmal bauen, dann ein CDP-Roundtrip pro Poll.
    let assistant_js = backend.sel_js("assistant_message", &["div.prose"]);
    let stop_js = WebBrainBackend::js_selectors(&backend.sel("stop_button"));
    let baseline_text = backend.baseline_text.borrow().clone();
    let deadline =
        webagent_core::timeouts::resolve_timeout("wait_response", &backend.brain_id, probe, None);
    let deadline = Instant::now() + Duration::from_secs_f64(deadline);

    let mut chat_proven = false;
    let mut chat_trigger = String::new();
    let mut stop_seen = false;
    let mut stop_clicked = false;
    let mut stop_gone = false;
    let mut frozen = false;
    let mut last_text = String::new();
    let mut stable_since = Instant::now();
    let mut block_polls = 0u32;
    let mut blocked = false;
    let mut poll_deadline_hit = false;
    let mut stop_unconfirmed = false;
    let mut stop_gone_since: Option<Instant> = None;

    loop {
        if Instant::now() >= deadline {
            poll_deadline_hit = true;
            break;
        }
        let (count, text, stop) = backend.probe_generation(&assistant_js, &stop_js, -1);
        let stop_visible = stop_driveable && stop;

        if !chat_proven {
            let text_changed = !text.trim().is_empty() && text != baseline_text;
            if count > baseline || stop_visible || text_changed {
                chat_proven = true;
                chat_trigger = if count > baseline {
                    "count>baseline".to_string()
                } else if stop_visible {
                    "stop sichtbar".to_string()
                } else {
                    "text geaendert".to_string()
                };
                tr.step(&format!("chat belegt ({chat_trigger})"));
            }
        }
        if stop_visible {
            if !stop_seen {
                tr.step("Stop-Button sichtbar");
            }
            stop_seen = true;
        }
        if chat_proven && stop_visible && !stop_clicked {
            stop_clicked = backend.click_first("stop_button");
            tr.step(&format!("Stop geklickt (wirksam: {stop_clicked})"));
        }
        if stop_clicked {
            if !stop_visible && !stop_gone {
                tr.step("Stop verschwunden");
                stop_gone = true;
                stop_gone_since = Some(Instant::now());
            }
            if !last_text.is_empty() && text == last_text && !frozen {
                tr.step("Text eingefroren");
                frozen = true;
            }
        }
        let text_stable = chat_proven && !text.is_empty() && text == last_text;
        if text_stable && stable_since.elapsed() >= Duration::from_secs(STABLE_DONE_SECS) {
            tr.step("Text still, Generierung beendet");
            break; // Generierung fertig (Text steht still) — Stop-Fenster vorbei.
        }
        if stop_clicked && stop_gone && frozen {
            tr.step("Stop nachweislich gewirkt");
            break; // Stop nachweislich gewirkt.
        }
        // Stop geklickt und verschwunden, aber der Text waechst weiter: der
        // Klick hat keine belegbare Wirkung. Das Urteil steht nach dem
        // Bestaetigungsfenster — nicht erst an der Deadline.
        if let Some(t) = stop_gone_since {
            if t.elapsed() >= Duration::from_secs(STOP_CONFIRM_SECS) {
                stop_unconfirmed = true;
                tr.step("Stop-Wirkung nicht bestaetigt (Text waechst weiter)");
                break;
            }
        }
        if !text_stable {
            stable_since = Instant::now();
        }
        last_text = text;

        block_polls += 1;
        if block_polls.is_multiple_of(BLOCK_POLL_EVERY) && backend.detect_block_banner().is_some() {
            tr.step("Block-Banner erkannt");
            blocked = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
    }
    tr.step(match (blocked, poll_deadline_hit, stop_unconfirmed) {
        (true, _, _) => "Poll-Ende: Block-Banner",
        (_, true, _) => "Poll-Ende: Deadline erreicht",
        (_, _, true) => "Poll-Ende: Stop-Wirkung nicht bestaetigt",
        (false, false, false) => "Poll-Ende: normales Ende (Stop/Stabilitaet)",
    });

    if blocked {
        // Rate-Limit/Blockade während der Probe: alles Unreachable `blocked`
        // (§10), nicht Failed — die Fähigkeit war gar nicht im Spiel.
        let reason = "blocked".to_string();
        if do_chat {
            let m = measure(
                "chat",
                String::new(),
                String::new(),
                false,
                reason.clone(),
                None,
            );
            let hash = cap_chat.map(|c| hash_for(backend, c)).unwrap_or(0);
            results.push(VerifyResult::new(m, ProofOutcome::Unreachable, hash, start));
        }
        if do_stop {
            let m = measure(
                "stop_generation",
                String::new(),
                String::new(),
                false,
                reason,
                None,
            );
            let hash = cap_stop.map(|c| hash_for(backend, c)).unwrap_or(0);
            results.push(VerifyResult::new(m, ProofOutcome::Unreachable, hash, start));
        }
        return results;
    }

    // --- chat belegt? ---
    tr.step("chat-Urteil");
    if do_chat {
        let cap = cap_chat.expect("chat im Katalog");
        let winner = resolve_fallback(backend, cap.needs).map(|(w, _)| w);
        let hash = hash_for(backend, cap);
        if chat_proven {
            let m = measure(
                cap.key,
                format!("baseline {baseline}"),
                String::new(),
                true,
                format!("chat belegt ({chat_trigger})"),
                winner,
            );
            results.push(VerifyResult::new(m, ProofOutcome::Passed, hash, start));
        } else {
            let m = measure(
                cap.key,
                String::new(),
                String::new(),
                false,
                "kein Antwort-Signal im Poll (Timeout)".to_string(),
                winner,
            );
            results.push(VerifyResult::new(m, ProofOutcome::Failed, hash, start));
        }
    }

    // --- stop_generation belegt? ---
    if do_stop && stop_driveable {
        let cap = cap_stop.expect("stop_generation im Katalog");
        let winner = resolve_fallback(backend, cap.needs).map(|(w, _)| w);
        let hash = hash_for(backend, cap);
        let (outcome, note) = if stop_seen && stop_clicked && stop_gone && frozen {
            (
                ProofOutcome::Passed,
                "Stop geklickt, verschwunden, Text eingefroren".to_string(),
            )
        } else if !stop_seen {
            (ProofOutcome::Failed, "Stop-Button nie sichtbar".to_string())
        } else if !stop_clicked {
            (
                ProofOutcome::Unreachable,
                "Stop war sichtbar, Klick kam nicht an".to_string(),
            )
        } else {
            (
                ProofOutcome::Unreachable,
                "Stop-Klick ohne belegbare Wirkung".to_string(),
            )
        };
        let m = measure(
            cap.key,
            String::new(),
            String::new(),
            outcome == ProofOutcome::Passed,
            note,
            winner,
        );
        results.push(VerifyResult::new(m, outcome, hash, Instant::now()));
    }

    // --- new_chat belegen: ZULETZT, wenn es etwas zu verlassen gibt ---
    //
    // Vorher stand das am Anfang der Sequenz. Ergebnis der ersten Messung
    // (2026-08-09): 8 von 8 `Failed`, immer "neuer Chat ohne URL-Wechsel", und
    // zwar ohne einen einzigen Selektorfehler. `get_conversation_ref` ist
    // `driver.current_url()`, und die Sitzung startet auf `brain_url` — das IST
    // der neue Chat. Es gab nichts zu verlassen.
    //
    // Nach der Probe existiert eine Konversation mit eigener URL; erst jetzt ist
    // der Wechsel echt. Nebeneffekt: das Konto bleibt auf einem leeren Chat
    // stehen statt im Probe-Gespraech.
    if do_new_chat {
        let cap = cap_by_key(targets, "new_chat").expect("new_chat im Katalog");
        if has_sel(&backend.selectors, cap.needs) {
            // MESSBEFUND 2026-08-10 (offen, nicht behoben): bei gemini haengt
            // das Ergebnis dieses Schritts davon ab, ob `stop_generation` im
            // selben Lauf geprueft wurde.
            //   ohne  --cap stop_generation:  Passed, "URL-Wechsel + Verlauf
            //                                 geleert (1 -> 0)"  (2x)
            //   mit   --cap stop_generation:  Failed, "1 -> 1"    (3x)
            // Ein Setzenlassen von 1,5 s hat NICHTS geaendert, die Vermutung
            // "Generierung laeuft noch" ist damit widerlegt — der Poll war
            // ohnehin bis zum Deadline (137 s) gelaufen. Wahrscheinlicher:
            // der Stop-Klick hinterlaesst bei gemini einen DOM-Zustand, in dem
            // der Neu-Chat-Anker nicht mehr trifft.
            //
            // Bewusst KEIN spekulativer Workaround an dieser Stelle: eine
            // Aenderung ohne Wirkungsnachweis waere genau das, was dieses
            // Modul sonst verhindert. Zum Klaeren braucht es einen
            // DOM-Abzug NACH dem Stop-Klick.
            tr.step("new_chat: Klick");
            let nc_start = Instant::now();
            let hash = hash_for(backend, cap);
            let before = backend.get_conversation_ref();
            // Zweites Kriterium: der Verlauf muss leer werden. Noetig fuer
            // Oberflaechen, die beim neuen Chat die URL NICHT wechseln —
            // gemini bleibt auf `/app` und meldete deshalb am 2026-08-09 einen
            // echten Versuch (845 ms) als Fehlschlag. Der Zaehler vor dem Klick
            // ist > 0, weil die Probe gerade gelaufen ist.
            let count_before = backend.assistant_count();
            let winner = resolve_fallback(backend, cap.needs).map(|(w, _)| w);
            match backend.new_chat() {
                Ok(()) => {
                    let after = backend.get_conversation_ref();
                    let count_after = backend.assistant_count();
                    let url_changed = after != before && after.is_some();
                    let (outcome, note) = new_chat_outcome(url_changed, count_before, count_after);
                    tr.step(&format!("new_chat: {note}"));
                    let m = measure(
                        cap.key,
                        before.unwrap_or_default(),
                        after.unwrap_or_default(),
                        outcome == ProofOutcome::Passed,
                        note,
                        winner,
                    );
                    results.push(VerifyResult::new(m, outcome, hash, nc_start));
                }
                Err(e) => {
                    // Kein frueher Return mehr: `new_chat` ist der letzte
                    // Schritt, es haengt nichts mehr daran.
                    let m = measure(
                        cap.key,
                        before.unwrap_or_default(),
                        String::new(),
                        false,
                        e,
                        winner,
                    );
                    results.push(VerifyResult::new(
                        m,
                        ProofOutcome::Unreachable,
                        hash,
                        nc_start,
                    ));
                }
            }
        }
    }

    results
}
