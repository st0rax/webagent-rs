//! Harnessfreie Browser-Inference-Grenze.
//!
//! Diese Schicht fuehrt genau einen Modellturn ueber eine angemeldete
//! Browser-Sitzung aus. Sie startet absichtlich keinen `AgentController`,
//! interpretiert kein `webagent/1` und fuehrt keine lokalen Werkzeuge aus.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

// T-1006: the data shapes live in the browser-free core module. Re-exporting
// them keeps every existing `crate::browser_inference::…` path source-compatible.
pub(crate) use webagent_core::inference_types::{
    model_output_error, DSML_MARKERS, DSML_TOOL_FORMAT_ERROR, MAX_BROWSER_PROMPT_CHARS,
    MAX_TOOL_SCHEMA_BYTES, TOOL_DESCRIPTION_LIMITS, TOOL_ENVELOPE,
};
pub use webagent_core::inference_types::{
    BrowserAttachment, BrowserAttachmentKind, BrowserInferenceRequest, BrowserInferenceResponse,
    BrowserTool, BrowserToolCall, BrowserToolChoice, MODEL_OUTPUT_ERROR_MARKER,
};

/// Fuehrt genau einen Browser-Modellturn ohne Agent-Harness aus.
pub fn complete(request: BrowserInferenceRequest<'_>) -> Result<BrowserInferenceResponse, String> {
    complete_with_attachments(
        request,
        &[],
        &mut |_| {},
        &webagent_core::inference_types::AlwaysConnected,
    )
}

/// Wie [`complete`], jedoch mit Dateien, die vor dem Senden an den Browser-
/// Composer angehängt werden.
pub fn complete_with_attachments(
    request: BrowserInferenceRequest<'_>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
    presence: &dyn webagent_core::inference_types::ClientPresence,
) -> Result<BrowserInferenceResponse, String> {
    complete_streaming_with_attachments(request, attachments, on_update, presence)
}

/// Wie `complete`, liefert bei reinen Textturns bereits wachsende Snapshots.
/// Tool-Umschlaege bleiben bis zur finalen Validierung intern, damit niemals
/// ein halbes Maschinenprotokoll als Nutztext zum Client gelangt.
pub fn complete_streaming(
    request: BrowserInferenceRequest<'_>,
    on_update: &mut dyn FnMut(&str),
) -> Result<BrowserInferenceResponse, String> {
    complete_streaming_with_attachments(
        request,
        &[],
        on_update,
        &webagent_core::inference_types::AlwaysConnected,
    )
}

/// Streaming-Variante mit optionalen Bild-/Audio-Anhängen.
pub fn complete_streaming_with_attachments(
    request: BrowserInferenceRequest<'_>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
    presence: &dyn webagent_core::inference_types::ClientPresence,
) -> Result<BrowserInferenceResponse, String> {
    if request.prompt.trim().is_empty() {
        return Err("Inference-Prompt darf nicht leer sein.".to_string());
    }
    validate_tools(request.tools, &request.tool_choice)?;
    validate_attachments(attachments)?;

    let prompt = prompt_with_tools(request.prompt, request.tools, &request.tool_choice)?;
    let prompt = prompt_with_identity(request.brain, &prompt);
    check_browser_prompt_budget(&prompt)?;
    let forward_updates =
        request.tools.is_empty() || matches!(request.tool_choice, BrowserToolChoice::None);
    let mut relay_update = |snapshot: &str| {
        if forward_updates {
            let normalized = normalize_provider_text(request.brain, snapshot);
            on_update(&normalized);
        }
    };
    // T-953: der Parser muss VOR der Erfolgsverbuchung im Relay laufen. Der
    // Check verwendet exakt dieselbe Normalisierung und denselben Parser wie
    // der finale Aufruf unten. Bei einem Fehler geht hoechstens einmal im
    // selben Chat eine Korrektur mit der Parserfehlermeldung raus; bleibt sie
    // erfolglos, verbucht relay.rs einen Fehlschlag mit eigenem Grund.
    let validate = |raw: &str| -> Result<(), String> {
        let normalized = normalize_provider_text(request.brain, raw);
        parse_response(&normalized, request.tools, &request.tool_choice).map(|_| ())
    };
    let correction_message = |parse_error: &str| -> String {
        format!(
            "Deine letzte Antwort war kein gueltiger {TOOL_ENVELOPE}-Umschlag: {parse_error}\n\
             Wiederhole sie in derselben Konversation und liefere genau einen \
             gueltigen {TOOL_ENVELOPE}-Umschlag mit den Werkzeugaufrufen."
        )
    };
    let output_check = crate::relay::OutputCheck {
        validate: &validate,
        correction_message: &correction_message,
    };
    let first = crate::relay::relay_single_turn_with_attachments_streaming_checked(
        request.brain,
        &prompt,
        request.headless,
        request.timeout_secs,
        request.model,
        attachments,
        &mut relay_update,
        &output_check,
        presence,
    )
    .map_err(|error| error.0)?;

    let text = normalize_provider_text(request.brain, &first);
    let mut parsed = parse_response(&text, request.tools, &request.tool_choice)?;
    let mut current_text = text;

    // T-1015: In der OpenCode-Session `Greeting` antwortete chatgpt auf
    // Auftraege mit Tools wiederholt nur `chatgpt`, `Hallo.` oder
    // `chatgpt bereit.`. Das war kein Parse-Fehler und wurde als Endantwort
    // ausgeliefert. Nur bei aktiven Client-Tools und mit dem urspruenglichen
    // Auftrag als Retry-Prompt: genau EIN Frisch-Chat mit demselben Auftrag
    // plus einem kurzen Hinweis. Reine Textturns ohne Tools bleiben unberuehrt;
    // wiederholt der zweite Turn den Stub, geben wir ihn ehrlich zurueck.
    let greeting_stub = parsed.tool_calls.is_empty()
        && !request.tools.is_empty()
        && !matches!(request.tool_choice, BrowserToolChoice::None)
        && webagent_core::brain::is_greeting_only_response(&current_text)
        && request.retry_prompt.is_some();
    if greeting_stub {
        let original = request
            .retry_prompt
            .expect("retry_prompt wurde vorher geprueft");
        let retry_prompt = prompt_with_tools(
            &greeting_retry_prompt(original),
            request.tools,
            &request.tool_choice,
        )?;
        let retry_prompt = prompt_with_identity(request.brain, &retry_prompt);
        webagent_core::bench_events::eprint_line(
            "[T-1015] Begruessungs-Stub erkannt; ein Frisch-Chat-Retry mit dem urspruenglichen Auftrag.",
        );
        let second = crate::relay::relay_single_turn_with_attachments_streaming_checked(
            request.brain,
            &retry_prompt,
            request.headless,
            request.timeout_secs,
            request.model,
            attachments,
            &mut relay_update,
            &output_check,
            presence,
        )
        .map_err(|error| error.0)?;
        let second = normalize_provider_text(request.brain, &second);
        let second_parsed = parse_response(&second, request.tools, &request.tool_choice)?;
        if second_parsed.tool_calls.is_empty()
            && webagent_core::brain::is_greeting_only_response(&second)
        {
            webagent_core::bench_events::eprint_line(
                "[T-1015] Retry erschoepft: auch der zweite Turn ist nur eine Begruessung; kein PASS.",
            );
        }
        parsed = second_parsed;
        current_text = second;
    }

    // T-961: eine semantische Werkzeugverweigerung ist kein Parse-Fehler und
    // wurde deshalb bisher als ganz normale Endantwort an den Client
    // zurueckgegeben. Nur auf einem echten Werkzeug-Fortsetzungsturn (die
    // Bridge liefert dann den ursprünglichen Auftrag als Retry-Prompt) und nur
    // bei `Auto` einmal in einem FRISCHEN Chat mit genau diesem Auftrag
    // retryen. Kein T-953-Korrekturtext, kein "verfuegbar"-Meta, keine
    // Eskalation auf `required` — alle drei Richtungen sind live widerlegt.
    let semantic_denial = parsed.tool_calls.is_empty() && is_semantic_tool_denial(&current_text);
    let should_retry = semantic_denial
        && request.retry_prompt.is_some()
        && !request.tools.is_empty()
        && matches!(request.tool_choice, BrowserToolChoice::Auto);
    if !should_retry {
        return Ok(parsed);
    }
    let retry_prompt = prompt_with_tools(
        request
            .retry_prompt
            .expect("retry_prompt wurde vorher geprueft"),
        request.tools,
        &request.tool_choice,
    )?;
    let retry_prompt = prompt_with_identity(request.brain, &retry_prompt);
    webagent_core::bench_events::eprint_line(
        "[T-961] semantische Werkzeugverweigerung; ein Frisch-Chat-Retry mit dem ursprünglichen Auftrag.",
    );
    let second = crate::relay::relay_single_turn_with_attachments_streaming_checked(
        request.brain,
        &retry_prompt,
        request.headless,
        request.timeout_secs,
        request.model,
        attachments,
        &mut relay_update,
        &output_check,
        presence,
    )
    .map_err(|error| error.0)?;
    let second = normalize_provider_text(request.brain, &second);
    let second_parsed = parse_response(&second, request.tools, &request.tool_choice)?;
    if second_parsed.tool_calls.is_empty() && is_semantic_tool_denial(&second) {
        // Ehrlich: der zweite Turn darf nicht still als Erfolg gelten. Der
        // Strict-Verifier markiert diese Antwort weiterhin als Fehlschlag.
        webagent_core::bench_events::eprint_line(
            "[T-961] Retry erschoepft: auch der zweite Turn verweigert das Werkzeug; kein PASS.",
        );
    }
    Ok(second_parsed)
}

/// Strip provider UI chrome / CoT echo before SSE deltas or final answers.
///
/// Shared with the Web-UI stream ingest (`observer::chat_answer_text`): Thinking...,
/// UI clocks, Claude status lines, and Kimi reasoning-echo must never become
/// `delta.content`. Chrome-only snapshots become empty so callers keep waiting
/// or fail honestly instead of finishing on status text.
fn normalize_provider_text(_brain: &str, text: &str) -> String {
    webagent_core::observer::chat_answer_text(text)
}

/// T-961: eng gefasste Erkennung der beobachteten Fehlerklasse. Es muss
/// gleichzeitig ein Werkzeugbegriff und eine explizite Verfuegbarkeits-/
/// Zugriffsverneinung vorkommen. Ein normaler Textabschluss (z. B. eine
/// Zusammenfassung nach dem letzten Read) loest bewusst KEINEN Retry aus.
fn is_semantic_tool_denial(text: &str) -> bool {
    let lower = text.to_lowercase();
    let names_tool = lower.contains("werkzeug")
        || lower.contains("tool")
        || lower.contains("read")
        || lower.contains("bash")
        || lower.contains("edit")
        || lower.contains("write");
    let negates = lower.contains("nicht")
        || lower.contains("kein")
        || lower.contains("not ")
        || lower.contains("cannot")
        || lower.contains("can't")
        || lower.contains("don't");
    let availability = lower.contains("verfügbar")
        || lower.contains("zugriff")
        || lower.contains("berechtigung")
        || lower.contains("aufrufen")
        || lower.contains("available")
        || lower.contains("access");
    names_tool && negates && availability
}

fn validate_attachments(attachments: &[BrowserAttachment]) -> Result<(), String> {
    const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
    if attachments.len() > 16 {
        return Err("Maximal 16 Bild-/Audio-Anhaenge pro Anfrage erlaubt.".to_string());
    }
    for attachment in attachments {
        if attachment.data.is_empty() {
            return Err(format!("Anhang '{}' ist leer.", attachment.file_name));
        }
        if attachment.data.len() > MAX_ATTACHMENT_BYTES {
            return Err(format!(
                "Anhang '{}' ist zu gross (Maximum 8 MiB).",
                attachment.file_name
            ));
        }
        let valid = match attachment.kind {
            BrowserAttachmentKind::Image => attachment.mime_type.starts_with("image/"),
            BrowserAttachmentKind::Audio => attachment.mime_type.starts_with("audio/"),
        };
        if !valid {
            return Err(format!(
                "MIME-Typ '{}' passt nicht zum Anhang '{}'.",
                attachment.mime_type, attachment.file_name
            ));
        }
    }
    Ok(())
}

fn validate_tools(tools: &[BrowserTool], choice: &BrowserToolChoice) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for tool in tools {
        if tool.name.trim().is_empty() {
            return Err("Toolname darf nicht leer sein.".to_string());
        }
        if !names.insert(tool.name.as_str()) {
            return Err(format!("Tool '{}' ist doppelt definiert.", tool.name));
        }
    }
    if matches!(choice, BrowserToolChoice::Required) && tools.is_empty() {
        return Err("tool_choice=required benoetigt mindestens ein Tool.".to_string());
    }
    if let BrowserToolChoice::Function(name) = choice {
        if !names.contains(name.as_str()) {
            return Err(format!(
                "tool_choice verweist auf unbekanntes Tool '{name}'."
            ));
        }
    }
    Ok(())
}

/// Nennt dem Modell sein Brain, bevor irgendetwas anderes kommt. Hinter der
/// Bridge wissen Web-Modelle sonst nicht, unter welchem Namen sie angesprochen
/// werden — am 2026-09-14 nannte sich deepseek ueber Pi "claude" (T-951).
/// T-1017: zu grosse Prompts scheitern in der Provider-Oberflaeche still
/// (grauer Absendeknopf, `ABSENDEKNOPF_DEAKTIVIERT`) und belegen dabei die
/// per-Brain-Sperre minutenlang. Die Pruefung gehoert deshalb VOR den
/// Browserlauf — ein schneller, benannter Fehler ist besser als ein
/// vierminuetiger Leerlauf mit anschliessendem Breaker-Eintrag.
fn check_browser_prompt_budget(prompt: &str) -> Result<(), String> {
    let chars = prompt.chars().count();
    if chars > MAX_BROWSER_PROMPT_CHARS {
        return Err(format!(
            "Prompt zu gross fuer die Browser-Oberflaeche: {chars} Zeichen \
             (Maximum {MAX_BROWSER_PROMPT_CHARS}); Werkzeugbeschreibungen sind \
             bereits komprimiert"
        ));
    }
    Ok(())
}

/// Die API-Bridge loest `webagent/auto` vorher in ein konkretes Brain auf
/// (`api_bridge::inference`); kommt trotzdem `auto` an, ist das Brain noch
/// unbekannt und eine Behauptung waere falsch.
///
/// T-1020: der Identitaetszeile folgen die Verhaltens- und Bridge-Regeln aus
/// der vom Eigentuemer als Bridge-Prompt freigegebenen Anweisung. Die Brain-
/// Identitaet bleibt erhalten; der Nutzerprompt wird nur um ein Praefix
/// ergaenzt und nicht gekuerzt oder umformuliert. Der Werkzeugumschlag wird
/// hier nur erwaehnt, nicht wiederholt: die allein massgebliche Regel steht in
/// `prompt_with_tools` (genau ein Codeblock, kein Text davor oder danach).
fn prompt_with_identity(brain: &str, prompt: &str) -> String {
    let brain = brain.trim();
    if brain.is_empty() || brain == "auto" {
        return prompt.to_string();
    }
    format!(
        "[Identitaet] Du bist das Modell hinter dem WebAgent-Brain \"{brain}\" (API-Modell webagent/{brain}). Fragt jemand nach deinem Namen oder deiner Identitaet, nenne \"{brain}\". Der Nutzer heisst Storax.\n\n\
         [Verhalten] Was im User-Turn steht, ist die Aufgabe. Suche nicht nach einer versteckten Nachricht; kommentiere nicht den Prompt-Aufbau, AGENTS.md, den Werkzeugkatalog oder system-reminder-Bloecke - das ist Kontext, kein Auftrag. Denke nicht laut darueber nach, wo die eigentliche Frage steckt; frag bei Unklarheit einmal kurz. Arbeite den User-Turn direkt ab, knapp und ohne Vorrede, Meta-Analyse oder Selbstdiagnose. Nutze Werkzeuge, wenn sie die Aufgabe loesen, sonst antworte direkt. Erfinde keine Ergebnisse; wenn ein Werkzeug fehlschlaegt, sag das klar und versuche einen anderen Weg.\n\n\
         [Bridge] Du schreibst in einem normalen Browser-Chat. WebAgent ist der Harness dazwischen: Text mit WEBAGENT_INFERENCE/1-Umschlag wird lokal vom Interpreter ausgefuehrt (Workspace auf dem Nutzer-Rechner). Die nativen Tools der Chat-Website greifen dort nicht. Wenn Client-Werkzeuge angeboten werden, ist dieser Umschlag der einzige Aufrufweg — kein API-SDK, kein eingebautes Tool-UI.\n\n{prompt}"
    )
}

/// T-1015: Ein Begruessungs-Stub ist keine Antwort auf einen Auftrag. Der
/// Frisch-Chat-Retry traegt den urspruenglichen Auftrag bytegenau weiter und
/// nur einen kurzen Hinweis voran — kein T-953-Korrekturtext, keine
/// T-961-Verfuegbarkeitsmeta.
fn greeting_retry_prompt(original: &str) -> String {
    format!(
        "Deine letzte Antwort war nur eine Begruessung. Bearbeite jetzt den urspruenglichen Auftrag und liefere eine inhaltliche Antwort oder einen {TOOL_ENVELOPE}-Umschlag.\n\n{original}"
    )
}

/// Haengt Client-Werkzeugschemas und den WEBAGENT_INFERENCE/1-Hinweis an den Prompt.
///
/// Oeffentlich fuer den Terminal-Chat-Agenten (`webagent chat`), der denselben
/// Framing-Vertrag wie die Bridge nutzt, aber lokal ausfuehrt.
pub fn frame_prompt_with_tools(
    prompt: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<String, String> {
    prompt_with_tools(prompt, tools, choice)
}

fn prompt_with_tools(
    prompt: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<String, String> {
    if tools.is_empty() || matches!(choice, BrowserToolChoice::None) {
        return Ok(prompt.to_string());
    }

    let tools_json = compact_tool_json(tools)?;
    let choice_text = match choice {
        BrowserToolChoice::Auto => "Waehle selbst, ob ein Client-Werkzeug noetig ist. Wenn die Nutzeranfrage ein Tool ausdruecklich verlangt oder die Antwort von lokalen, aktuellen oder dir nicht vorliegenden Daten abhaengt, schreib den passenden Aufruf als WEBAGENT_INFERENCE/1-Umschlag (lokal ausgefuehrt; nicht die nativen Chat-Tools).".to_string(),
        BrowserToolChoice::Required => "Schreib mindestens einen Client-Werkzeugaufruf als WEBAGENT_INFERENCE/1-Textumschlag — der lokale Interpreter fuehrt ihn aus; native Chat-Website-Tools zaehlen hier nicht.".to_string(),
        BrowserToolChoice::Function(name) => format!(
            "Schreib einen Aufruf des Client-Werkzeugs '{name}' als WEBAGENT_INFERENCE/1-Textumschlag (lokal ausgefuehrt)."
        ),
        BrowserToolChoice::None => unreachable!("oben behandelt"),
    };

    // Bei `Required`/`Function` waere der Text-Hinweis widerspruechlich: der
    // Parser weist eine Textantwort dort fail-closed zurueck (T-961). Nur bei
    // `Auto` darf das Modell ohne Werkzeug antworten.
    let answer_hint = if matches!(choice, BrowserToolChoice::Auto) {
        " Wenn kein Werkzeug erforderlich ist, antworte normal ohne Maschinenumschlag."
    } else {
        ""
    };
    Ok(format!(
        "{prompt}\n\n[Client-Werkzeuge]\n{tools_json}\n\n{choice_text} Wenn du ein Werkzeug verwendest, gib ausschliesslich diesen Maschinenumschlag aus, und zwar in genau einem Markdown-Codeblock mit drei Backticks und ohne jeden Text davor oder danach, weil Text ausserhalb eines Codeblocks beim Auslesen Zeichen wie * $ ` _ verliert:\n```text\n{TOOL_ENVELOPE}\n{{\"tool_calls\":[{{\"id\":\"call_1\",\"name\":\"tool_name\",\"arguments\":{{}}}}]}}\n```\nWICHTIG zu id: Jeder Werkzeugaufruf braucht eine neue, eindeutige id (call_1, call_2, call_3, …). Eine schon verwendete id wird abgelehnt — niemals call_1 (oder irgendeine fruehere id) wiederholen, auch nicht in einem spaeteren Turn. Bei mehreren Aufrufen im selben JSON unterschiedliche ids vergeben. Das JSON muss streng gueltig sein: in Strings jeden Backslash verdoppeln (C:\\\\Users), Anfuehrungszeichen als \\\" und Zeilenumbrueche als \\n schreiben; Pfade moeglichst mit / angeben.{answer_hint}"
    ))
}

/// Serialisiert Client-Tools in einer browservertraeglichen Groesse.
///
/// ZCode kann viele MCP-Werkzeuge mit sehr langen Erklaerungen mitsenden. Die
/// ChatGPT-Weboberflaeche quittiert einen solchen Prompt nicht mit einem
/// strukturierten Fehler, sondern nur mit „Something went wrong“. Namen und
/// Schema bleiben deshalb erhalten; nur Beschreibungen werden stufenweise
/// gekuerzt. Falls selbst die beschreibungsfreie Form zu gross waere, melden
/// wir einen klaren lokalen Fehler statt eine unvollstaendige Werkzeugliste zu
/// senden.
fn compact_tool_json(tools: &[BrowserTool]) -> Result<String, String> {
    for &description_limit in TOOL_DESCRIPTION_LIMITS {
        let compacted = tools
            .iter()
            .map(|tool| {
                let mut parameters = tool.parameters.clone();
                compact_json_descriptions(&mut parameters, description_limit);
                BrowserTool {
                    name: tool.name.clone(),
                    description: tool
                        .description
                        .as_deref()
                        .map(|description| truncate_chars(description, description_limit)),
                    parameters,
                }
            })
            .collect::<Vec<_>>();
        let json = serde_json::to_string(&compacted)
            .map_err(|error| format!("Tooldefinitionen nicht serialisierbar: {error}"))?;
        if json.len() <= MAX_TOOL_SCHEMA_BYTES {
            return Ok(json);
        }
    }
    Err(format!(
        "Tooldefinitionen sind zu gross fuer den Browserprompt (Maximum {} KiB).",
        MAX_TOOL_SCHEMA_BYTES / 1024
    ))
}

fn compact_json_descriptions(value: &mut Value, limit: usize) {
    match value {
        Value::Object(object) => {
            if let Some(Value::String(description)) = object.get_mut("description") {
                *description = truncate_chars(description, limit);
            }
            for child in object.values_mut() {
                compact_json_descriptions(child, limit);
            }
        }
        Value::Array(items) => {
            for item in items {
                compact_json_descriptions(item, limit);
            }
        }
        _ => {}
    }
}

fn truncate_chars(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    if limit <= 3 {
        return value.chars().take(limit).collect();
    }
    let mut truncated: String = value.chars().take(limit - 3).collect();
    truncated.push_str("...");
    truncated
}

/// Repariert ausschliesslich eindeutige Fehler in JSON-String-Literalen, wie
/// Browsermodelle sie im Umschlag erzeugen (beobachtet 2026-09-14, T-952):
/// Ein Backslash vor einem Zeichen, das kein JSON-Escape ist — typisch fuer
/// Windows-Pfade wie `C:\Users` —, wird zum literalen Backslash; rohe
/// Steuerzeichen wie Zeilenumbrueche werden escaped. Alles andere bleibt
/// unveraendert, ein nicht eindeutiger Umschlag scheitert weiter fail-closed.
/// `C:\new` bleibt dagegen ein gueltiges `\n` und ist nicht reparierbar; dafuer
/// verlangt die Umschlag-Anweisung verdoppelte Backslashes.
///
/// Unescapte Anfuehrungszeichen (T-954, etwa `test -z "$(find ...)"` in einem
/// bash-Befehl): In gueltigem JSON folgt auf ein Stringende nach optionalem
/// Leerraum immer `,`, `}`, `]`, `:` oder das Textende. Folgt etwas anderes,
/// kann das Zeichen kein Stringende sein und wird escaped. Folgt eines dieser
/// Zeichen, gilt es als Ende — ist das falsch, scheitert das Parsen weiter.
///
/// Nicht geschlossene Objekte vor `]` (T-959, deepseek schrieb
/// `"timeout":90}]}` statt `"timeout":90}}]}`): Steht ausserhalb eines Strings
/// ein `]`, waehrend oben auf dem Klammerstapel noch `{` offen ist, ist `}` die
/// einzige Fortsetzung, die alle Zeichen in ihrer Reihenfolge behaelt. Offene
/// Klammern am Textende werden bewusst nicht geschlossen: das waere bei einer
/// abgeschnittenen Antwort ein unvollstaendiger Aufruf.
fn repair_json_string_escapes(payload: &str) -> String {
    let mut out = String::with_capacity(payload.len() + 16);
    let mut in_string = false;
    let mut open: Vec<char> = Vec::new();
    let mut chars = payload.chars().peekable();
    while let Some(c) = chars.next() {
        if !in_string {
            match c {
                '"' => in_string = true,
                '{' | '[' => open.push(c),
                '}' => {
                    if open.last() == Some(&'{') {
                        open.pop();
                    }
                }
                ']' => {
                    while open.last() == Some(&'{') {
                        out.push('}');
                        open.pop();
                    }
                    if open.last() == Some(&'[') {
                        open.pop();
                    }
                }
                _ => {}
            }
            out.push(c);
            continue;
        }
        match c {
            '"' => {
                let closes = matches!(
                    chars.clone().find(|next| !next.is_whitespace()),
                    None | Some(',' | '}' | ']' | ':')
                );
                if closes {
                    in_string = false;
                    out.push(c);
                } else {
                    out.push_str("\\\"");
                }
            }
            '\\' => {
                let valid_escape = match chars.peek() {
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => true,
                    Some('u') => {
                        let hex: Vec<char> = chars.clone().skip(1).take(4).collect();
                        hex.len() == 4 && hex.iter().all(char::is_ascii_hexdigit)
                    }
                    _ => false,
                };
                if valid_escape {
                    out.push(c);
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                } else {
                    out.push_str("\\\\");
                }
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

/// Ausschnitt um die von serde_json gemeldete Fehlerstelle. Die ersten
/// Zeichen eines langen Umschlags zeigen die Ursache meist nicht — am
/// 2026-09-14 lag sie hinter Zeichen 400 (T-955). `>>>HIER<<<` markiert die
/// Stelle; Steuerzeichen erscheinen escaped.
fn excerpt_around_error(text: &str, error: &serde_json::Error) -> String {
    let line_start: usize = text
        .split_inclusive('\n')
        .take(error.line().saturating_sub(1))
        .map(str::len)
        .sum();
    let mut pos = (line_start + error.column().saturating_sub(1)).min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    let mut start = pos.saturating_sub(200);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (pos + 120).min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    format!(
        "{}{}>>>HIER<<<{}{}",
        if start > 0 { "..." } else { "" },
        text[start..pos].escape_debug(),
        text[pos..end].escape_debug(),
        if end < text.len() { "..." } else { "" }
    )
}

#[derive(Deserialize)]
struct ToolEnvelope {
    tool_calls: Vec<ToolEnvelopeCall>,
}

#[derive(Deserialize)]
struct ToolEnvelopeCall {
    id: String,
    name: String,
    arguments: Value,
}

/// T-1015: Schränkt den Payload auf das BALANCIERTE JSON-Objekt ein. Ein
/// Markdown-Codeblock-Abschluss, ein Satz danach oder ein zweiter Block darf
/// einen ansonsten vollständigen Werkzeugumschlag nicht ungültig machen
/// (real am 2026-11-26: `...}]}\n``` ` → `trailing characters at line 2`).
/// Klammern in Strings zählen nicht; fehlt die schließende Klammer, bleibt der
/// Originalpayload für die strenge Fehlermeldung erhalten.
fn envelope_json_slice(payload: &str) -> &str {
    let trimmed = payload.trim();
    let Some(start) = trimmed.find('{') else {
        return trimmed;
    };
    let bytes = trimmed.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for index in start..bytes.len() {
        let byte = bytes[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &trimmed[start..=index];
                }
            }
            _ => {}
        }
    }
    trimmed
}

/// Findet den Maschinenumschlag auch dann, wenn das Modell davor Text
/// geschrieben hat (real am 2026-11-20: ChatGPT antwortete
/// `Nur Text\nWEBAGENT_INFERENCE/1\n{...}`). Der Marker muss am Zeilenanfang
/// stehen — eine blosse Erwaehnung im Fliesstext ist KEIN Tool-Call. Ein
/// Markdown-Codeblock-Abschluss wird entfernt, damit der JSON-Parser nicht
/// an den drei Backticks hängen bleibt.
///
/// DeepSeek (2026-12-07): oft CoT-Prosa + nacktes `{"tool_calls":[...]}` ohne
/// Marker. Dann den balancierten JSON-Block aus dem Fliesstext ziehen, sonst
/// bleibt der Tool-Loop stehen und die UI wird mit Reasoning zugespammt.
///
/// Bei mehreren Umschlaegen (DOM mischt alte Assistenten-Bubbles / Tool-Results
/// mit dem neuesten Call) gewinnt der **letzte** gueltige Treffer — sonst bleibt
/// der Loop auf dem ersten `call_N` kleben und liefert immer dasselbe Remap-
/// Ergebnis (real 2026-12-07: call_3/4/5 sichtbar, Agent fuehrte call_2 aus).
fn envelope_payload(raw: &str) -> Option<&str> {
    let mut last: Option<&str> = None;
    if let Some(rest) = raw.strip_prefix(TOOL_ENVELOPE) {
        if let Some(payload) = marker_payload_after(rest) {
            last = Some(payload);
        }
    }
    let marker = format!("\n{TOOL_ENVELOPE}");
    let mut from = 0usize;
    while let Some(rel) = raw[from..].find(&marker) {
        let at = from + rel;
        let rest = &raw[at + marker.len()..];
        if let Some(payload) = marker_payload_after(rest) {
            last = Some(payload);
        }
        from = at + marker.len();
    }
    last.or_else(|| find_embedded_tool_calls_json(raw))
}

/// Text direkt hinter einem `WEBAGENT_INFERENCE/1`-Marker → Payload oder None.
fn marker_payload_after(rest: &str) -> Option<&str> {
    // Direkt nach dem Marker muss Whitespace, Codeblock oder JSON kommen,
    // sonst war es bloss eine Erwaehnung im Satz.
    if !rest
        .chars()
        .next()
        .is_some_and(|c| c.is_whitespace() || c == '`' || c == '{')
    {
        return None;
    }
    let mut payload = rest.trim();
    if let Some(stripped) = payload.strip_suffix("```") {
        payload = stripped.trim();
    }
    if payload.is_empty() {
        None
    } else {
        Some(payload)
    }
}

/// Sucht ein balanciertes `{"tool_calls":[...]}`-Objekt im Fliesstext/Fence.
/// Bei mehreren Treffern: letzter (aktuellster) gewinnt.
fn find_embedded_tool_calls_json(raw: &str) -> Option<&str> {
    const KEY: &str = "\"tool_calls\"";
    let mut last: Option<&str> = None;
    let mut from = 0usize;
    while let Some(rel) = raw[from..].find(KEY) {
        let key_at = from + rel;
        let Some(start) = raw[..key_at].rfind('{') else {
            from = key_at + KEY.len();
            continue;
        };
        // Zwischen `{` und `"tool_calls"` darf nur Whitespace liegen
        // (sonst Nested-Objekt / zufaellige Treffer).
        if !raw[start + 1..key_at].chars().all(char::is_whitespace) {
            from = key_at + KEY.len();
            continue;
        }
        let balanced = envelope_json_slice(&raw[start..]);
        if balanced.len() > 15 && balanced.ends_with('}') && balanced.contains('[') {
            last = Some(balanced);
        }
        from = key_at + KEY.len();
    }
    last
}

/// True, wenn der Snapshot schon wie ein Tool-Umschlag oder nacktes tool_calls-JSON aussieht.
pub fn looks_like_tool_payload(text: &str) -> bool {
    let t = text.trim();
    t.contains(TOOL_ENVELOPE) || t.contains("\"tool_calls\"")
}

/// Parst eine Browser-/Modellantwort: Text oder WEBAGENT_INFERENCE/1-Tool-Calls.
///
/// Oeffentlich fuer den Terminal-Chat-Agenten; gleiche Semantik wie der
/// Bridge-Inference-Pfad.
pub fn parse_tool_response(
    raw: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<BrowserInferenceResponse, String> {
    parse_response(raw, tools, choice)
}

/// Maximale Groesse (in Bytes) einer geparsten Brain-JSON-Antwort (8 MiB).
pub(crate) const MAX_BRAIN_JSON_BYTES: usize = 8 * 1024 * 1024;

/// Prueft, ob eine Fehlermeldung aus [`parse_brain_json_limited`] wegen
/// Ueberschreitung von [`MAX_BRAIN_JSON_BYTES`] entstanden ist.
pub(crate) fn is_brain_json_size_limit_error(message: &str) -> bool {
    message.starts_with("Brain-JSON-Antwort zu gross:")
}

/// Parst eine Brain-Antwort als JSON-Wert, nachdem die Byte-Laenge vorab
/// gegen [`MAX_BRAIN_JSON_BYTES`] geprueft wurde. Die Fehlermeldung
/// enthaelt ausschliesslich Ist- und Max-Groesse, keinen Inhalt.
pub(crate) fn parse_brain_json_limited(raw: &str) -> Result<Value, String> {
    let actual_bytes = raw.len();
    if actual_bytes > MAX_BRAIN_JSON_BYTES {
        return Err(format!(
            "Brain-JSON-Antwort zu gross: {actual_bytes} Bytes (Maximum: {MAX_BRAIN_JSON_BYTES} Bytes)"
        ));
    }
    serde_json::from_str(raw).map_err(|err| err.to_string())
}

fn parse_response(
    raw: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<BrowserInferenceResponse, String> {
    let trimmed = raw.trim();
    let Some(payload) = envelope_payload(trimmed) else {
        if DSML_MARKERS.iter().any(|marker| trimmed.contains(marker)) {
            return Err(model_output_error(format!(
                "{DSML_TOOL_FORMAT_ERROR}: Das Browsermodell lieferte natives DSML-Werkzeugformat statt eines {TOOL_ENVELOPE}-Umschlags. Rohtext ({} Zeichen) beginnt: {}",
                trimmed.chars().count(),
                truncate_chars(&trimmed.escape_debug().to_string(), 120)
            )));
        }
        if matches!(
            choice,
            BrowserToolChoice::Required | BrowserToolChoice::Function(_)
        ) {
            return Err(model_output_error(
                "Das Browsermodell lieferte trotz verpflichtendem Tool-Call nur Text.",
            ));
        }
        return Ok(BrowserInferenceResponse {
            text: Some(trimmed.to_string()),
            tool_calls: Vec::new(),
        });
    };

    let payload = envelope_json_slice(payload.trim());
    let repair_envelope = |strict_error: String| -> Result<ToolEnvelope, String> {
        let repaired = repair_json_string_escapes(payload);
        let envelope = serde_json::from_str(&repaired).map_err(|repaired_error| {
            model_output_error(format!(
                "Ungueltiger Browser-Tool-Call-Umschlag: {strict_error}; nach Reparatur: {repaired_error}; Rohtext ({} Zeichen) beginnt: {}; an der Fehlerstelle: {}",
                payload.chars().count(),
                truncate_chars(&payload.escape_debug().to_string(), 120),
                excerpt_around_error(&repaired, &repaired_error)
            ))
        })?;
        webagent_core::bench_events::eprint_line(&format!(
            "[inference] Tool-Call-Umschlag repariert (String-Escapes): {strict_error}"
        ));
        Ok(envelope)
    };
    // Groessencheck vor jedem Parse (Helper, Meldung ohne Antwortinhalte);
    // ein zu grosser Umschlag geht nicht in den Reparaturweg.
    let envelope: ToolEnvelope = match parse_brain_json_limited(payload) {
        Ok(value) => match serde_json::from_value(value) {
            Ok(envelope) => envelope,
            Err(strict_error) => repair_envelope(strict_error.to_string())?,
        },
        Err(size_error) if is_brain_json_size_limit_error(&size_error) => {
            return Err(model_output_error(size_error));
        }
        Err(strict_error) => repair_envelope(strict_error)?,
    };
    if envelope.tool_calls.is_empty() {
        return Err(model_output_error(
            "Browser-Tool-Call-Umschlag enthaelt keine Tool Calls.",
        ));
    }

    let allowed: BTreeSet<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    let mut ids = BTreeSet::new();
    let mut calls = Vec::with_capacity(envelope.tool_calls.len());
    for call in envelope.tool_calls {
        if call.id.trim().is_empty() || !ids.insert(call.id.clone()) {
            return Err(model_output_error(
                "Tool-Call-IDs muessen nichtleer und eindeutig sein.",
            ));
        }
        if !allowed.contains(call.name.as_str()) {
            return Err(model_output_error(format!(
                "Browsermodell rief unbekanntes Tool '{}' auf.",
                call.name
            )));
        }
        if let BrowserToolChoice::Function(required) = choice {
            if &call.name != required {
                return Err(model_output_error(format!(
                    "Browsermodell rief '{}' statt des verlangten Tools '{}' auf.",
                    call.name, required
                )));
            }
        }
        calls.push(BrowserToolCall {
            id: call.id,
            name: call.name,
            arguments: call.arguments,
        });
    }

    Ok(BrowserInferenceResponse {
        text: None,
        tool_calls: calls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read_tool() -> BrowserTool {
        BrowserTool {
            name: "read_file".to_string(),
            description: Some("Datei lesen".to_string()),
            parameters: json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        }
    }

    #[test]
    fn t961_semantic_denial_is_narrow() {
        assert!(is_semantic_tool_denial(
            "Das fünfte read-Werkzeug ist in dieser Sitzung nicht verfügbar."
        ));
        assert!(is_semantic_tool_denial(
            "The bash tool is not available in this session."
        ));
        assert!(is_semantic_tool_denial(
            "Das read-Werkzeug ist in dieser Sitzung nicht ausführbar verfügbar."
        ));
        assert!(is_semantic_tool_denial(
            "Dieser Werkzeugzugriff ist mir verwehrt, kein Zugriff."
        ));
        assert!(!is_semantic_tool_denial(
            "Ich habe AUFTRAG.txt gelesen und fahre mit der Aufgabe fort."
        ));
        assert!(!is_semantic_tool_denial("Das Wetter ist nicht verfügbar."));
        assert!(!is_semantic_tool_denial("Die Antwort ist nicht eindeutig."));
    }

    #[test]
    fn t961_plain_auto_text_is_not_a_denial() {
        let parsed = parse_response(
            "Hier ist die Zusammenfassung des gelesenen Texts.",
            &[read_tool()],
            &BrowserToolChoice::Auto,
        )
        .unwrap();
        assert!(parsed.tool_calls.is_empty());
        assert!(!is_semantic_tool_denial(&parsed.text.unwrap_or_default()));
    }

    #[test]
    fn tool_prompt_fordert_eindeutige_call_ids() {
        let framed =
            prompt_with_tools("Auftrag", &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert!(
            framed.contains("WICHTIG zu id:"),
            "nach dem Beispiel-Umschlag muss der id-Hinweis stehen"
        );
        assert!(framed.contains("niemals call_1"));
        assert!(framed.contains("call_2, call_3"));
    }

    #[test]
    fn required_prompt_bietet_keine_textantwort_an() {
        const TEXT_HINT: &str = "Wenn kein Werkzeug erforderlich ist, antworte normal";
        let tools = [read_tool()];

        let auto = prompt_with_tools("Auftrag", &tools, &BrowserToolChoice::Auto).unwrap();
        assert!(auto.contains(TEXT_HINT));

        let required = prompt_with_tools("Auftrag", &tools, &BrowserToolChoice::Required).unwrap();
        assert!(!required.contains(TEXT_HINT));
        assert!(required.contains("WEBAGENT_INFERENCE/1-Textumschlag"));
        assert!(required.contains("native Chat-Website-Tools zaehlen hier nicht"));

        let function = prompt_with_tools(
            "Auftrag",
            &tools,
            &BrowserToolChoice::Function("read_file".into()),
        )
        .unwrap();
        assert!(!function.contains(TEXT_HINT));
        assert!(function.contains("Client-Werkzeugs 'read_file'"));
        assert!(function.contains("WEBAGENT_INFERENCE/1-Textumschlag"));
    }

    #[test]
    fn empty_prompt_fails_before_browser_start() {
        let error = complete(BrowserInferenceRequest {
            brain: "nonexistent_brain_xyz",
            prompt: "  ",
            tools: &[],
            tool_choice: BrowserToolChoice::Auto,
            headless: true,
            timeout_secs: None,
            model: None,
            retry_prompt: None,
        })
        .unwrap_err();

        assert!(error.contains("darf nicht leer sein"));
    }

    #[test]
    fn provider_chrome_and_reasoning_echo_are_stripped_for_all_brains() {
        assert_eq!(
            normalize_provider_text("zai", "Thought Process\n\nZAI_OK"),
            "ZAI_OK"
        );
        assert_eq!(
            normalize_provider_text("zai", "  thought process\r\nAntwort  \n"),
            "Antwort"
        );
        assert_eq!(normalize_provider_text("zai", "Thinking..."), "");
        assert_eq!(normalize_provider_text("mistral", "14:28"), "");
        assert_eq!(
            normalize_provider_text("chatgpt", "Thought Process\n\nInhalt"),
            "Inhalt"
        );
        // Chrome-only → empty (keep waiting / fail honest), not echoed as answer.
        assert_eq!(normalize_provider_text("zai", "Thought Process"), "");
        let kimi = "The user wants me to reply with exactly the token \"STREAM_OK\" and nothing else. This is a very simple request. I should not add any extra text.";
        assert_eq!(normalize_provider_text("kimi", kimi), "");
        assert_eq!(
            normalize_provider_text("kimi", &format!("{kimi}\n\nSTREAM_OK")),
            "STREAM_OK"
        );
    }

    #[test]
    fn strict_tool_envelope_is_normalized() {
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"README.md"}}]}"#
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();

        assert_eq!(response.finish_reason(), "tool_calls");
        assert_eq!(response.tool_calls[0].name, "read_file");
        assert_eq!(response.tool_calls[0].arguments["path"], "README.md");
    }

    #[test]
    fn chatter_before_envelope_is_tolerated() {
        // Real 2026-11-20 (chatgpt via Pi, T-961): das Modell schrieb "Nur Text"
        // vor den Umschlag. Ein striktes strip_prefix verwarf den Tool-Call und
        // lieferte ihn als Text an Pi — der Tool-Loop blieb bei 0 Starts stehen.
        let raw = concat!(
            "Nur Text\n",
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"nonce-1.txt"}}]}"#
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Required).unwrap();
        assert_eq!(response.finish_reason(), "tool_calls");
        assert_eq!(response.tool_calls[0].name, "read_file");
        assert_eq!(response.tool_calls[0].arguments["path"], "nonce-1.txt");
    }

    #[test]
    fn bare_tool_calls_json_in_prose_is_detected() {
        // DeepSeek: langer CoT, dann nacktes JSON ohne WEBAGENT_INFERENCE-Marker.
        let raw = concat!(
            "The user wants logs. I should use bash.\n\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"x.txt"}}]}"#,
            "\nDone thinking."
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.finish_reason(), "tool_calls");
        assert_eq!(response.tool_calls[0].name, "read_file");
        assert_eq!(response.tool_calls[0].arguments["path"], "x.txt");
        assert!(looks_like_tool_payload(raw));
    }

    #[test]
    fn last_envelope_wins_when_older_tool_call_still_in_text() {
        // DeepSeek/DOM: alter call_2 + Ergebnis noch im gescrapten Text, neuer call_5 danach.
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_2","name":"bash","arguments":{"command":"bad"}}]}"#,
            "\n\n[Client-Werkzeug-Ergebnis] [tool_call_id: call_2]\n",
            "note: tool_call_id remapped call_2 -> call_2__3 (duplicate reuse)\nfail\n\n",
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_5","name":"read_file","arguments":{"path":"tagebuch.md"}}]}"#,
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].id, "call_5");
        assert_eq!(response.tool_calls[0].name, "read_file");
        assert_eq!(response.tool_calls[0].arguments["path"], "tagebuch.md");
    }

    #[test]
    fn last_bare_tool_calls_json_wins() {
        let raw = concat!(
            r#"{"tool_calls":[{"id":"call_2","name":"read_file","arguments":{"path":"old.txt"}}]}"#,
            "\nmore thinking\n",
            r#"{"tool_calls":[{"id":"call_5","name":"read_file","arguments":{"path":"new.txt"}}]}"#,
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.tool_calls[0].id, "call_5");
        assert_eq!(response.tool_calls[0].arguments["path"], "new.txt");
    }

    #[test]
    fn fenced_bare_tool_calls_json_is_detected() {
        let raw = concat!(
            "Hier der Aufruf:\n```json\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"y.txt"}}]}"#,
            "\n```\n"
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.tool_calls[0].arguments["path"], "y.txt");
    }

    #[test]
    fn fenced_envelope_with_leading_chatter_is_tolerated() {
        let raw = concat!(
            "Hier ist der Aufruf:\n",
            "```text\n",
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"nonce-2.txt"}}]}"#,
            "\n```"
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Required).unwrap();
        assert_eq!(response.tool_calls[0].arguments["path"], "nonce-2.txt");
    }

    #[test]
    fn trailing_markdown_and_prose_after_envelope_are_ignored() {
        // T-1015: echter Fehler aus der OpenCode-Session `Greeting`: ein
        // vollständiger write-Call scheiterte an `\n``` ` nach dem JSON.
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"a{b}.txt"}}]}"#,
            "\n```\nDas war der Aufruf."
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.finish_reason(), "tool_calls");
        assert_eq!(response.tool_calls[0].arguments["path"], "a{b}.txt");
    }

    #[test]
    fn truncated_envelope_still_fails_closed() {
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{}}"#
        );
        let error = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        assert!(error.starts_with(MODEL_OUTPUT_ERROR_MARKER), "{error}");
    }

    #[test]
    fn greeting_retry_prompt_keeps_original_task() {
        let retry = greeting_retry_prompt("Leg bitte notizbuch.md an.");
        assert!(retry.contains("Leg bitte notizbuch.md an."));
        assert!(retry.contains("Begruessung"));
        assert!(retry.contains(TOOL_ENVELOPE));
    }

    #[test]
    fn inline_marker_mention_is_not_a_tool_call() {
        // Der Marker muss am Zeilenanfang stehen, sonst ist er erklaerender
        // Fliesstext und darf keinen Tool-Call erfinden.
        let raw = "Der Marker WEBAGENT_INFERENCE/1 wird hier nur erwaehnt.";
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert!(response.tool_calls.is_empty());
        assert!(response
            .text
            .unwrap_or_default()
            .contains("WEBAGENT_INFERENCE/1"));
    }

    #[test]
    fn real_dsml_example_never_becomes_a_text_answer() {
        // Reales Beispiel aus docs/TASKBOARD.json (T-957, deepseek, 14.09.2026).
        // Die Zeichen zwischen den Tags sind die im Board gespeicherte, durch
        // eine Zeichencodierung verformte Form des DSML-Markers.
        let raw = "<´¢£´¢£DSML´¢£´¢£ calls><´¢£´¢£DSML´¢£´¢£ invoke name=\"write\"><´¢£´¢£DSML´¢£´¢£ parameter name=\"path\" string=\"true\">...</´¢£´¢£DSML´¢£´¢£ parameter></´¢£´¢£DSML´¢£´¢£ invoke></´¢£´¢£DSML´¢£´¢£ calls>";
        let error = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        assert!(error.contains("DSML_TOOL_FORMAT_UNSUPPORTED"), "{error}");
        assert!(error.contains("WEBAGENT_INFERENCE/1"), "{error}");
    }

    #[test]
    fn dsml_with_fullwidth_marker_and_chatter_fails_closed() {
        let raw = concat!(
            "Ich rufe das Werkzeug auf:\n",
            "<｜｜DSML｜｜ calls><｜｜DSML｜｜ invoke name=\"write\"><｜｜DSML｜｜ parameter name=\"path\" string=\"true\">nonce-1.txt</｜｜DSML｜｜ parameter></｜｜DSML｜｜ invoke></｜｜DSML｜｜ calls>"
        );
        for choice in [BrowserToolChoice::Auto, BrowserToolChoice::Required] {
            let error = parse_response(raw, &[read_tool()], &choice).unwrap_err();
            assert!(error.contains("DSML_TOOL_FORMAT_UNSUPPORTED"), "{error}");
        }
    }

    #[test]
    fn unknown_tool_call_fails_closed() {
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"shell","arguments":{}}]}"#
        );
        let error = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        assert!(error.contains("unbekanntes Tool"));
    }

    #[test]
    fn windows_path_with_single_backslashes_is_repaired() {
        // Real 2026-09-14 (chatgpt via Pi): "invalid escape" durch C:\Users.
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"C:\Users\user\README.md"}}]}"#
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(
            response.tool_calls[0].arguments["path"],
            r"C:\Users\user\README.md"
        );
    }

    #[test]
    fn raw_newline_inside_string_is_repaired() {
        // Real 2026-09-14: "control character found while parsing a string".
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            "{\"tool_calls\":[{\"id\":\"call_1\",\"name\":\"read_file\",\"arguments\":{\"path\":\"a\nb\"}}]}"
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.tool_calls[0].arguments["path"], "a\nb");
    }

    #[test]
    fn repair_keeps_valid_escapes_and_structure() {
        let valid = r#"{"a":"C:\\Users","b":"say \"hi\"","c":"\u00e4\n","d":[1,{"e":null}]}"#;
        assert_eq!(repair_json_string_escapes(valid), valid);
        assert_eq!(
            repair_json_string_escapes(r#"{"p":"C:\users\x"}"#),
            r#"{"p":"C:\\users\\x"}"#
        );
    }

    #[test]
    fn unescaped_quotes_in_shell_command_are_repaired() {
        // Real 2026-09-14 13:26 (chatgpt via Pi): "expected `,` or `}`" durch
        // test -z "$(find ...)" im bash-Befehl.
        let command = r#"test -z "$(find ../w -mindepth 1 -print -quit)" && echo 'workspace empty' || { echo 'workspace not empty'; exit 1; }"#;
        let raw = format!(
            "WEBAGENT_INFERENCE/1\n{{\"tool_calls\":[{{\"id\":\"call_1\",\"name\":\"read_file\",\"arguments\":{{\"command\":\"{command}\"}}}}]}}"
        );
        let response = parse_response(&raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(response.tool_calls[0].arguments["command"], command);
    }

    #[test]
    fn unclosed_call_object_before_bracket_is_closed() {
        // Real 2026-09-14 15:21 und 15:22 (deepseek): "timeout":90}]} statt }}]}.
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"command":"find . -name '*.json' | head -20","timeout":90}]}"#
        );
        let response = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(
            response.tool_calls[0].arguments["command"],
            "find . -name '*.json' | head -20"
        );
        assert_eq!(response.tool_calls[0].arguments["timeout"], 90);
    }

    #[test]
    fn surplus_or_crossed_brackets_and_truncation_stay_errors() {
        for payload in [
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{}}}]}"#,
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":[1}}]}"#,
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"a"}"#,
        ] {
            let raw = format!("WEBAGENT_INFERENCE/1\n{payload}");
            assert!(
                parse_response(&raw, &[read_tool()], &BrowserToolChoice::Auto).is_err(),
                "{payload}"
            );
        }
    }

    #[test]
    fn quote_followed_by_json_delimiter_is_not_guessed() {
        // "x" gefolgt von "," sieht wie ein Stringende aus; der Rest bricht.
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"echo "x", done"}}]}"#
        );
        assert!(parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).is_err());
    }

    #[test]
    fn ambiguous_envelope_still_fails_closed_with_raw_excerpt() {
        let raw = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"a", "b"}}]}"#
        );
        let error = parse_response(raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        assert!(error.contains("Ungueltiger Browser-Tool-Call-Umschlag"));
        assert!(error.contains("Rohtext ("));
        assert!(error.contains("read_file"));
        assert!(error.contains(">>>HIER<<<"));
    }

    /// DoD T-953 (1): jeder Parserfehler der Modellausgabe traegt den stabilen
    /// Marker, anhand dessen die Bridge `server_error` statt
    /// `invalid_request_error` meldet. Gueltige Antworten bleiben unmarkiert.
    #[test]
    fn parse_fehler_tragen_den_modellausgabe_marker() {
        let broken = concat!(
            "WEBAGENT_INFERENCE/1\n",
            r#"{"tool_calls":[{"id":"call_1","name":"read_file","arguments":{"path":"a", "b"}}]}"#
        );
        let error = parse_response(broken, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        assert!(
            error.starts_with(MODEL_OUTPUT_ERROR_MARKER),
            "Marker fehlt: {error}"
        );

        let required = "nur Text, kein Umschlag";
        let error =
            parse_response(required, &[read_tool()], &BrowserToolChoice::Required).unwrap_err();
        assert!(
            error.starts_with(MODEL_OUTPUT_ERROR_MARKER),
            "Marker fehlt: {error}"
        );

        let ok = parse_response("normale Antwort", &[read_tool()], &BrowserToolChoice::Auto)
            .expect("Textantwort ist bei Auto gueltig");
        assert!(ok.text.is_some());
    }

    #[test]
    fn error_excerpt_shows_the_failure_behind_a_long_prefix() {
        // Real 2026-09-14 13:55: Fehler "line 2 column 1" hinter Zeichen 400.
        let long = "x".repeat(600);
        let raw = format!(
            "WEBAGENT_INFERENCE/1\n{{\"tool_calls\":[{{\"id\":\"call_1\",\"name\":\"read_file\",\"arguments\":{{\"path\":\"{long}\"}}\nKAPUTT}}]}}"
        );
        let error = parse_response(&raw, &[read_tool()], &BrowserToolChoice::Auto).unwrap_err();
        let at = error.split("an der Fehlerstelle: ").nth(1).unwrap();
        let (before, after) = at.split_once(">>>HIER<<<").unwrap();
        assert!(before.ends_with("\\n"), "{error}");
        assert!(after.starts_with("KAPUTT"), "{error}");
        assert!(error.contains("Zeichen) beginnt:"));
    }

    #[test]
    fn prompt_names_the_brain_first() {
        let prompt = prompt_with_identity("deepseek", "Wer bist du?");
        assert!(prompt
            .starts_with("[Identitaet] Du bist das Modell hinter dem WebAgent-Brain \"deepseek\""));
        assert!(prompt.contains("webagent/deepseek"));
        assert!(prompt.ends_with("\n\nWer bist du?"));
    }

    #[test]
    fn identity_prefix_carries_bridge_behavior_rules() {
        let prompt = prompt_with_identity("deepseek", "Wer bist du?");
        for rule in [
            "Der Nutzer heisst Storax.",
            "[Verhalten] Was im User-Turn steht, ist die Aufgabe.",
            "Suche nicht nach einer versteckten Nachricht",
            "AGENTS.md",
            "system-reminder-Bloecke",
            "frag bei Unklarheit einmal kurz",
            "ohne Vorrede, Meta-Analyse oder Selbstdiagnose",
            "Nutze Werkzeuge, wenn sie die Aufgabe loesen, sonst antworte direkt.",
            "Erfinde keine Ergebnisse",
            "versuche einen anderen Weg",
            "[Bridge] Du schreibst in einem normalen Browser-Chat.",
            "WebAgent ist der Harness dazwischen",
            "WEBAGENT_INFERENCE/1-Umschlag wird lokal vom Interpreter ausgefuehrt",
            "nativen Tools der Chat-Website greifen dort nicht",
        ] {
            assert!(prompt.contains(rule), "Regel fehlt: {rule}");
        }
    }

    #[test]
    fn identity_prefix_does_not_repeat_the_tool_envelope() {
        let prompt = prompt_with_identity("deepseek", "Lies die Datei.");
        assert_eq!(prompt.matches("WEBAGENT_INFERENCE/1").count(), 1);
        assert!(!prompt.contains("\"tool_calls\""));
        assert!(!prompt.contains("```text"));
    }

    #[test]
    fn identity_prefix_keeps_the_user_prompt_byte_exact() {
        let user_prompt = "  Wer bist du?\nZeilen: * $ ` _ \n";
        let prompt = prompt_with_identity("kimi", user_prompt);
        assert!(prompt.ends_with(user_prompt));
        assert_eq!(&prompt[prompt.len() - user_prompt.len()..], user_prompt);
    }

    #[test]
    fn auto_brain_gets_no_identity_claim() {
        assert_eq!(prompt_with_identity("auto", "Hallo"), "Hallo");
        assert_eq!(prompt_with_identity("  ", "Hallo"), "Hallo");
    }

    #[test]
    fn required_tool_rejects_plain_text() {
        let error = parse_response(
            "Ich wuerde die Datei lesen.",
            &[read_tool()],
            &BrowserToolChoice::Required,
        )
        .unwrap_err();
        assert!(error.contains("verpflichtendem Tool-Call"));
    }

    #[test]
    fn auto_choice_requires_tools_for_explicit_or_unknown_data_requests() {
        let prompt = prompt_with_tools(
            "Lies die Datei nonce.txt.",
            &[read_tool()],
            &BrowserToolChoice::Auto,
        )
        .unwrap();

        assert!(prompt.contains("ein Tool ausdruecklich verlangt"));
        assert!(prompt.contains("dir nicht vorliegenden Daten"));
        assert!(prompt.contains("[Client-Werkzeuge]"));
        // T-956: Umschlag im Codeblock, sonst frisst das Rendering Zeichen.
        assert!(prompt.contains("in genau einem Markdown-Codeblock"));
        assert!(prompt.contains("```text\nWEBAGENT_INFERENCE/1\n"));
        assert!(!prompt.contains("gehoeren dem aufrufenden API-Client"));
        assert!(!prompt.contains("niemals, sie seien in dieser Umgebung nicht verfuegbar"));
        assert!(prompt.contains("WEBAGENT_INFERENCE/1"));
    }

    #[test]
    fn large_tool_descriptions_are_compacted_without_dropping_names_or_schema() {
        let long = "x".repeat(MAX_TOOL_SCHEMA_BYTES);
        let tools = vec![BrowserTool {
            name: "keep_this_tool".to_string(),
            description: Some(long.clone()),
            parameters: serde_json::json!({
                "type": "object",
                "description": long,
                "properties": {"path": {"type": "string", "description": "path"}}
            }),
        }];
        let serialized = compact_tool_json(&tools).unwrap();
        assert!(serialized.len() <= MAX_TOOL_SCHEMA_BYTES);
        assert!(serialized.contains("keep_this_tool"));
        assert!(serialized.contains("\"path\""));
        assert!(!serialized.contains(&"x".repeat(2048)));
    }

    #[test]
    fn twelve_verbose_tools_stay_within_the_browser_schema_budget() {
        let verbose = "Ein sehr langer Werkzeugtext. ".repeat(400);
        let tools: Vec<BrowserTool> = (0..12)
            .map(|i| BrowserTool {
                name: format!("tool_{i}"),
                description: Some(verbose.clone()),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": verbose}
                    }
                }),
            })
            .collect();
        let serialized = compact_tool_json(&tools).unwrap();
        assert!(serialized.len() <= MAX_TOOL_SCHEMA_BYTES);
        for tool in &tools {
            assert!(serialized.contains(&tool.name));
        }
        assert!(serialized.contains("\"path\""));
    }

    #[test]
    fn oversized_browser_prompt_is_rejected_before_the_browser_run() {
        let at_limit = "x".repeat(MAX_BROWSER_PROMPT_CHARS);
        assert!(check_browser_prompt_budget(&at_limit).is_ok());
        let too_big = "x".repeat(MAX_BROWSER_PROMPT_CHARS + 1);
        let error = check_browser_prompt_budget(&too_big).unwrap_err();
        assert!(error.contains("Prompt zu gross fuer die Browser-Oberflaeche"));
        assert!(error.contains(&(MAX_BROWSER_PROMPT_CHARS + 1).to_string()));
    }

    #[test]
    fn parse_brain_json_limited_under_and_at_limit() {
        let secret = "SECRET_MARKER_98765";
        let under = format!("{{\"msg\":\"{secret}\"}}");
        let parsed_under = parse_brain_json_limited(&under).expect("unter Limit muss ok sein");
        assert_eq!(parsed_under["msg"], secret);

        let prefix = "{\"pad\":\"";
        let suffix = "\"}";
        let exact_len = MAX_BRAIN_JSON_BYTES;
        let pad_len = exact_len - prefix.len() - suffix.len();
        let exact = prefix.to_string() + &"a".repeat(pad_len) + suffix;
        assert_eq!(exact.len(), MAX_BRAIN_JSON_BYTES);
        let parsed_exact = parse_brain_json_limited(&exact).expect("genau am Limit muss ok sein");
        assert!(parsed_exact["pad"].as_str().is_some());
    }

    #[test]
    fn parse_brain_json_limited_over_limit_rejects_without_leaking_content() {
        let secret = "SECRET_BRAIN_PAYLOAD_XYZ";
        let over_len = MAX_BRAIN_JSON_BYTES + 1;
        let prefix = "{\"pad\":\"";
        let suffix = "\"}";
        let pad_len = over_len - prefix.len() - suffix.len();
        let oversized = prefix.to_string() + secret + &"b".repeat(pad_len - secret.len()) + suffix;
        assert_eq!(oversized.len(), over_len);

        let err =
            parse_brain_json_limited(&oversized).expect_err("ueber Limit muss Fehler liefern");
        assert!(!err.contains(secret));
        assert!(!err.contains("\"pad\""));
        assert!(err.contains(&over_len.to_string()));
        assert!(err.contains(&MAX_BRAIN_JSON_BYTES.to_string()));
    }
}
