//! Unit tests for the send pipeline (T-1035 moved from send.rs).

use super::{
    char_by_char_fallback_for, should_refill_after_unproven_empty, submission_is_proven,
    SHORT_PROMPT_TYPE_CHARS,
};
use crate::browser::WebBrainBackend;
use crate::mock_page::{MockPageDriver, MockPageState};
use serde_json::json;
use webagent_core::inference_types::{BrowserAttachment, BrowserAttachmentKind};

#[test]
fn t1014_zeichenweises_nachtippen_nur_fuer_kurze_prompts() {
    assert!(char_by_char_fallback_for("hi"));
    assert!(char_by_char_fallback_for(
        &"x".repeat(SHORT_PROMPT_TYPE_CHARS)
    ));
    assert!(!char_by_char_fallback_for(
        &"x".repeat(SHORT_PROMPT_TYPE_CHARS + 1)
    ));
    // Gemessene Live-Promts aus 2026-11-26T17:57 (43.609 Zeichen).
    assert!(!char_by_char_fallback_for(&"x".repeat(43_609)));
}

#[test]
fn empty_composer_without_proof_triggers_refill() {
    assert!(should_refill_after_unproven_empty(false, false));
    assert!(!should_refill_after_unproven_empty(false, true));
    assert!(!should_refill_after_unproven_empty(true, false));
    assert!(!should_refill_after_unproven_empty(true, true));
}

#[test]
fn deepseek_preferiert_send_button_statt_enter() {
    let ds = WebBrainBackend::from_config("deepseek").expect("deepseek");
    assert!(
        ds.strat_flag("composer_submit_button"),
        "DeepSeek: Enter leert den Draft — Button-Submit noetig"
    );
    assert!(ds.strat_flag("submit_retry_when_disabled"));
    assert_eq!(ds.strat_ms("submit_max_attempts", 0), 6);
}

#[test]
fn chatgpt_dom_rehydration_is_not_a_send_proof_without_user_echo() {
    assert!(!submission_is_proven(true, false, true, false, true, false));
    assert!(submission_is_proven(true, true, true, false, false, false));
    assert!(submission_is_proven(true, false, false, true, false, false));
}

/// T-1034: gemini/qwen steuern Submit ueber Semantik-Keys, nicht ueber
/// `send_strategy` → Funktionsname.
#[test]
fn t1034_gemini_qwen_nutzen_submit_mode_statt_send_strategy() {
    for id in ["gemini", "qwen"] {
        let backend = WebBrainBackend::from_config(id).expect(id);
        assert!(
            backend.sel("send_strategy").is_empty(),
            "{id}: send_strategy muss weg"
        );
        assert_eq!(
            backend.strat_first("submit_mode").as_deref(),
            Some("alternate_click_enter"),
            "{id}"
        );
    }
    let gemini = WebBrainBackend::from_config("gemini").expect("gemini");
    assert!(gemini.strat_flag("send_handle_interruptions"));
    assert!(gemini.strat_flag("submit_retry_when_disabled"));
    assert_eq!(gemini.strat_ms("submit_max_attempts", 0), 3);
    assert_eq!(gemini.strat_ms("submit_settle_ms", 0), 200);
    let qwen = WebBrainBackend::from_config("qwen").expect("qwen");
    assert!(!qwen.strat_flag("send_handle_interruptions"));
    assert_eq!(qwen.strat_ms("submit_max_attempts", 0), 4);
    assert_eq!(qwen.strat_ms("submit_settle_ms", 0), 300);
}

/// T-939: Die Wahl des trusted-CDP-Uploads ist keine brain_id-Verzweigung
/// mehr, sondern deklarierte Selektordaten. qwen/zai/mistral tragen den
/// Marker, kimi/chatgpt/gemini nicht.
#[test]
fn qwen_zai_mistral_waehlen_trusted_cdp_aus_selektordaten() {
    for id in ["qwen", "zai", "mistral"] {
        let backend = WebBrainBackend::from_config(id).expect(id);
        assert!(!backend.sel("attach_trusted_cdp").is_empty(), "{id}");
    }
    for id in ["kimi", "chatgpt", "gemini"] {
        let backend = WebBrainBackend::from_config(id).expect(id);
        assert!(backend.sel("attach_trusted_cdp").is_empty(), "{id}");
    }
}

fn png_attachment() -> BrowserAttachment {
    BrowserAttachment {
        kind: BrowserAttachmentKind::Image,
        file_name: "red.png".into(),
        mime_type: "image/png".into(),
        data: vec![0x89, 0x50, 0x4e, 0x47],
    }
}

/// T-943: Der `composer_char_count`-Ausdruck, den `ensure_composer_full`
/// gegen die gewuenschte Textlaenge prueft.
fn char_count_expr(backend: &WebBrainBackend) -> String {
    let list = WebBrainBackend::js_selectors(&backend.sel("composer"));
    WebBrainBackend::js_scan(
        &list,
        "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){if(el.isContentEditable||'value' in el){var n=(el.value!==undefined?el.value:(el.innerText||'')).length;if(n>0)return n;}}}",
        "0",
    )
}

/// T-943: Eine still gekuerzte Eingabe (Composer enthaelt deutlich weniger
/// Zeichen als der gewuenschte Text — z.B. gemini bei ~32k) wird als
/// benannter ContentCheck-Fehler gemeldet, nicht als Erfolg.
#[test]
fn gekuerzte_eingabe_ist_contentcheck_fehler() {
    let text = "x".repeat(1000);
    let probe = WebBrainBackend::from_config("gemini").expect("gemini");
    let expr = char_count_expr(&probe);
    let state = MockPageState::new().on_eval(&expr, json!(200));
    let backend = WebBrainBackend::from_config("gemini").expect("gemini");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
    let err = backend
        .ensure_composer_full(&text)
        .expect_err("gekuerzte Eingabe muss scheitern");
    assert!(err.contains("gekuerzt"), "{err}");
    assert!(err.contains("200 von 1000"), "{err}");
}

/// T-943: Eine vollstaendige Eingabe passiert die Pruefung (kein falscher
/// Alarm fuer den Normalfall).
#[test]
fn vollstaendige_eingabe_passiert_contentcheck() {
    let text = "x".repeat(1000);
    let probe = WebBrainBackend::from_config("gemini").expect("gemini");
    let expr = char_count_expr(&probe);
    let state = MockPageState::new().on_eval(&expr, json!(1000));
    let backend = WebBrainBackend::from_config("gemini").expect("gemini");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
    assert!(backend.ensure_composer_full(&text).is_ok());
}

fn backend_with_char_count(count: u64) -> WebBrainBackend {
    let probe = WebBrainBackend::from_config("gemini").expect("gemini");
    let expr = char_count_expr(&probe);
    let state = MockPageState::new().on_eval(&expr, json!(count));
    let backend = WebBrainBackend::from_config("gemini").expect("gemini");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
    backend
}

/// Der ContentCheck darf nur den gemessenen Puffer akzeptieren. Bei 1000
/// Zeichen sind das 16 und nicht mehr 100 oder 90 — eine Luecke knapp
/// jenseits der Grenze muss benannt scheitern.
#[test]
fn contentcheck_akzeptiert_nur_den_gemessenen_puffer() {
    let text = "x".repeat(1000);
    let reserve = WebBrainBackend::composer_length_reserve(&text);
    assert_eq!(reserve, 16);
    assert!(backend_with_char_count((1000 - reserve) as u64)
        .ensure_composer_full(&text)
        .is_ok());
    let err = backend_with_char_count((1000 - reserve - 1) as u64)
        .ensure_composer_full(&text)
        .expect_err("Luecke jenseits des Puffers muss scheitern");
    assert!(err.contains("gekuerzt"), "{err}");
}

/// Minimal eval map so attach_files can reach the native CDP call without a
/// live DOM. Unmatched probes fall back via MockPageState::default_eval.
fn attach_eval_state(signal_after_native: u64) -> MockPageState {
    let signal_expr = r#"(function(){
            var sels=[
                '[data-attachment]','[data-testid*="attachment" i]',
                '[data-testid*="file" i]','[class*="attachment" i]',
                '[class*="file-preview" i]','[class*="image-thumbnail" i]','img[src^="blob:"]',
                '[aria-label*="attachment" i]','[aria-label*="angehängt" i]'
            ],n=0;
            for(var i=0;i<sels.length;i++)try{
                var els=document.querySelectorAll(sels[i]);
                for(var j=0;j<els.length;j++){
                    var e=els[j],r=e.getBoundingClientRect(),s=window.getComputedStyle(e);
                    if(r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden')n++;
                }
            }catch(e){}
            return n;
        })()"#;
    let dispatch_expr = r#"(function(){
                var inputs=document.querySelectorAll('input[type=file]');
                if(!inputs.length)return false;
                var ok=false;
                for(var i=0;i<inputs.length;i++){
                    try{
                        inputs[i].dispatchEvent(new Event('input',{bubbles:true,cancelable:true}));
                        inputs[i].dispatchEvent(new Event('change',{bubbles:true,cancelable:true}));
                        try{inputs[i].dispatchEvent(new InputEvent('input',{bubbles:true,cancelable:true}));}catch(e0){}
                        ok=true;
                    }catch(e){}
                }
                return ok;
            })()"#;
    MockPageState::new()
            .with_default_eval(json!(0))
            .on_eval(
                "document.querySelectorAll('input[type=file]').length",
                json!(1),
            )
            .on_eval_seq(signal_expr, vec![json!(0), json!(signal_after_native)])
            .on_eval(
                "(function(){var n=0;document.querySelectorAll('input[type=file]').forEach(function(i){n+=i.files?i.files.length:0;});return n;})()",
                json!(1),
            )
            .on_eval(dispatch_expr, json!(true))
}

#[test]
fn qwen_attach_calls_native_set_file_input_files() {
    let state = attach_eval_state(1).with_file_upload_ok(true);
    let mut backend = WebBrainBackend::from_config("qwen").expect("qwen");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
    backend
        .attach_files(&[png_attachment()])
        .expect("trusted upload should confirm via mock signal");
    assert!(
        state.set_file_input_files_calls() >= 1,
        "qwen must use PageDriver::set_file_input_files (CDP FileChooser/drag)"
    );
}

#[test]
fn zai_attach_calls_native_set_file_input_files() {
    let state = attach_eval_state(1).with_file_upload_ok(true);
    let mut backend = WebBrainBackend::from_config("zai").expect("zai");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
    backend
        .attach_files(&[png_attachment()])
        .expect("zai trusted upload");
    assert!(state.set_file_input_files_calls() >= 1);
}

#[test]
fn mistral_attach_prefers_native_cdp_before_failing() {
    let state = attach_eval_state(1).with_file_upload_ok(true);
    let mut backend = WebBrainBackend::from_config("mistral").expect("mistral");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
    backend
        .attach_files(&[png_attachment()])
        .expect("mistral trusted upload");
    assert!(
        state.set_file_input_files_calls() >= 1,
        "mistral must attempt native CDP upload (not only clipboard paste)"
    );
}

/// After a successful native CDP call, qwen/zai/mistral may clear the
/// transient input. Soft-accept that vanishing control so the vision turn
/// can still prove the upload (matches live mistral behaviour).
#[test]
fn qwen_soft_accepts_native_ok_when_input_vanishes() {
    let signal_expr = r#"(function(){
            var sels=[
                '[data-attachment]','[data-testid*="attachment" i]',
                '[data-testid*="file" i]','[class*="attachment" i]',
                '[class*="file-preview" i]','[class*="image-thumbnail" i]','img[src^="blob:"]',
                '[aria-label*="attachment" i]','[aria-label*="angehängt" i]'
            ],n=0;
            for(var i=0;i<sels.length;i++)try{
                var els=document.querySelectorAll(sels[i]);
                for(var j=0;j<els.length;j++){
                    var e=els[j],r=e.getBoundingClientRect(),s=window.getComputedStyle(e);
                    if(r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden')n++;
                }
            }catch(e){}
            return n;
        })()"#;
    let dispatch_expr = r#"(function(){
                var inputs=document.querySelectorAll('input[type=file]');
                if(!inputs.length)return false;
                var ok=false;
                for(var i=0;i<inputs.length;i++){
                    try{
                        inputs[i].dispatchEvent(new Event('input',{bubbles:true,cancelable:true}));
                        inputs[i].dispatchEvent(new Event('change',{bubbles:true,cancelable:true}));
                        try{inputs[i].dispatchEvent(new InputEvent('input',{bubbles:true,cancelable:true}));}catch(e0){}
                        ok=true;
                    }catch(e){}
                }
                return ok;
            })()"#;
    let state = MockPageState::new()
            .with_default_eval(json!(0))
            .with_file_upload_ok(true)
            // No durable input after the native call (chooser/drag consumed it).
            .on_eval(
                "document.querySelectorAll('input[type=file]').length",
                json!(0),
            )
            .on_eval(signal_expr, json!(0))
            .on_eval(
                "(function(){var n=0;document.querySelectorAll('input[type=file]').forEach(function(i){n+=i.files?i.files.length:0;});return n;})()",
                json!(0),
            )
            .on_eval(dispatch_expr, json!(false));
    let mut backend = WebBrainBackend::from_config("qwen").expect("qwen");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
    backend
        .attach_files(&[png_attachment()])
        .expect("qwen should soft-accept vanished input after native Ok");
    assert!(state.set_file_input_files_calls() >= 1);
}

/// Grosse Prompts duerfen den WebView-Loop nicht in einem Stueck
/// blockieren (8s-Page-Befehl-Timeout bei lebendiger Seite, blinkender
/// Cursor): fill_composer stueckelt insert_text in Bloecke, kleine Texte
/// bleiben ein einziger Aufruf.
///
/// Die Blockgroesse liegt bei 500 Zeichen: ein einzelner `insertText` ueber
/// ~2 kB verlor bei ChatGPT den Inhalt bis auf ein Zeichen (ProseMirror-
/// Reflow), der 8s-Recv-Timeout der Page-Befehle kann zudem greifen, bevor
/// der Block uebertragen ist.
#[test]
fn fill_composer_chunks_large_prompts() {
    let state = MockPageState::new().with_default_eval(json!({"x": 5.0, "y": 5.0}));
    let backend = WebBrainBackend::from_config("deepseek").expect("deepseek");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
    let composer_js = backend.sel_js("composer", &[]);
    let big = "x".repeat(5000);
    backend.fill_composer(&composer_js, &big);
    let payloads = state.insert_text_payloads();
    assert_eq!(
        payloads.len(),
        10,
        "5000 Zeichen muessen in 10 Bloecken a 500 landen"
    );
    assert_eq!(
        payloads.concat(),
        big,
        "Bloecke muessen Reihenfolge und Inhalt erhalten"
    );

    let state2 = MockPageState::new().with_default_eval(json!({"x": 5.0, "y": 5.0}));
    let backend2 = WebBrainBackend::from_config("deepseek").expect("deepseek");
    backend2.attach_page_driver(Box::new(MockPageDriver::new(state2.clone())));
    let composer_js2 = backend2.sel_js("composer", &[]);
    backend2.fill_composer(&composer_js2, "klein");
    assert_eq!(
        state2.insert_text_calls(),
        1,
        "kleine Texte bleiben ein einziger Aufruf"
    );
}
