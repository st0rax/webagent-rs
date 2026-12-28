//! Capability matching rules for surface classification.

/// Ein Suchmuster fuer eine Faehigkeit.
pub(crate) struct Rule {
    pub(crate) capability_key: &'static str,
    pub(crate) selector_key: &'static str,
    /// Treffer in irgendeiner Beschriftungsquelle. **Mehrsprachig**: die
    /// Oberflaechen laufen hier auf Deutsch. Ein rein englisches Muster greift
    /// nie — claudes Stopp-Knopf heisst „Antwort stoppen", nicht „stop".
    pub(crate) needles: &'static [&'static str],
    /// Diese Woerter schliessen einen Treffer aus (Falschfreunde).
    pub(crate) excludes: &'static [&'static str],
    /// Nur Kandidaten mit einer dieser `role`-Werte sind Kandidaten; `None`
    /// = jede Rolle erlaubt. Fuer Menue-Eintraege (`model_option`) zwingend,
    /// sonst matcht z.B. „Projekte" auf die Modell-Option, weil der Teilstring
    /// „pro" im aria-label steckt.
    pub(crate) roles: Option<&'static [&'static str]>,
}

macro_rules! rule {
    ($cap:expr, $key:expr, $needles:expr, $excludes:expr $(,)?) => {
        Rule {
            capability_key: $cap,
            selector_key: $key,
            needles: $needles,
            excludes: $excludes,
            roles: None,
        }
    };
    ($cap:expr, $key:expr, $needles:expr, $excludes:expr, $roles:expr $(,)?) => {
        Rule {
            capability_key: $cap,
            selector_key: $key,
            needles: $needles,
            excludes: $excludes,
            roles: Some($roles),
        }
    };
}

pub(crate) const RULES: &[Rule] = &[
    rule!(
        "chat",
        "send_button",
        &[
            "send",
            "senden",
            "absenden",
            "abschicken",
            "nachricht senden",
            "send prompt",
            "send message",
        ],
        &[
            "sprach",
            "voice",
            "audio",
            // Muse-Rate-Limit-Banner enthalten „send“/„senden“, sind aber
            // kein Senden-Knopf. Ohne diese Ausschluesse verdrahtet die
            // Gegenprobe den Bannertext als send_button.
            "can't send",
            "keine nachrichten senden",
        ],
    ),
    rule!(
        "stop_generation",
        "stop_button",
        &[
            "stop",
            "stopp",
            "stoppen",
            "abbrechen",
            "beenden",
            "antwort stoppen",
            "generierung beenden",
            "stop streaming",
        ],
        &["sprach", "voice"],
    ),
    rule!(
        "new_chat",
        "new_chat_button",
        &[
            "new chat",
            "neuer chat",
            "neue unterhaltung",
            "neuer thread",
            "new conversation",
            "neues gespraech",
            "neues gespräch",
            // Muse beschriftet den Nebenchat so; „new chat“ steckt nicht
            // als Teilstring in „new side chat“.
            "new side chat",
            "neuer nebenchat",
        ],
        &["temporary", "temporaer", "temporär"],
    ),
    rule!(
        "temporary_chat",
        "temporary_chat_button",
        &[
            "temporary chat",
            "temporaerer chat",
            "temporärer chat",
            "temporary",
            "temporaer",
            "temporär",
            "incognito",
            "inkognito",
        ],
        &[],
    ),
    rule!(
        "deep_research",
        "deep_research_toggle",
        &[
            "deep research",
            "deepresearch",
            "tiefe recherche",
            "tiefenrecherche",
            "ausfuehrliche recherche",
            "ausführliche recherche",
        ],
        &[],
    ),
    rule!(
        "web_search",
        "web_search_toggle",
        &[
            "web search",
            "websuche",
            "web-suche",
            "im internet suchen",
            "search the web",
            "internetsuche",
        ],
        &["deep"],
    ),
    rule!(
        "reasoning_toggle",
        "reasoning_toggle",
        &["reason", "denken", "nachdenken", "think", "thinking"],
        &["stufe", "effort", "tiefe"],
    ),
    rule!(
        "regenerate",
        "regenerate_button",
        &[
            "regenerate",
            "neu erzeugen",
            "neu generieren",
            "erneut versuchen",
            "try again",
            "wiederholen",
        ],
        &[],
    ),
    // VOR der allgemeinen Login-Regel: „Anmelden mit Google" enthaelt
    // „anmelden" und wurde deshalb als gewoehnlicher Login-Knopf eingeordnet
    // (von der Gegenprobe gegen selectors/chatgpt.json gefunden). Der
    // Unterschied ist keine Feinheit — wer den SSO-Knopf fuer den Login-Knopf
    // haelt, landet in einem fremden Anmeldedialog statt im Formular.
    rule!(
        "chat",
        "google_sso_button",
        &[
            "mit google",
            "with google",
            "continue with google",
            "weiter mit google",
            "google fortfahren",
            "google-konto",
        ],
        &[],
    ),
    rule!(
        "chat",
        "login_button",
        &[
            "anmelden",
            "log in",
            "sign in",
            "signin",
            "einloggen",
            "login",
            "se connecter",
            "sich anmelden",
        ],
        // Anbieter-Anmeldungen sind eigene Knoepfe, keine Login-Knoepfe.
        &[
            "ab",
            "aus",
            "logout",
            "abmelden",
            "google",
            "apple",
            "microsoft"
        ],
    ),
    rule!(
        "model_switch",
        "model_menu",
        &[
            "modell",
            "model selector",
            "choose model",
            "switch model",
            "modell wählen",
            "change model",
            "model",
        ],
        // „item"/„entry" bezeichnet einen EINTRAG in der Liste, nicht den
        // Knopf, der sie oeffnet. Von der Gegenprobe gegen selectors/zai.json
        // gefunden: `[data-testid='model-item']` wurde als model_menu
        // eingeordnet. Wer den Eintrag fuer den Oeffner haelt, klickt beim
        // Modellwechsel ins Leere, solange das Menue zu ist.
        //
        // Bewusst NUR die zusammengesetzten Muster: das Einzelwort „item"
        // kollidiert mit Tailwinds `items-center`, das im Klassen-Attribut
        // praktisch jedes Buttons steckt — am 2026-08-12 am live Perplexity-
        // DOM gemessen, wo der echte Modell-Knopf deshalb nie als model_menu
        // klassifiziert wurde.
        &[
            "option",
            "model item",
            "model entry",
            "einstellung",
            "vereinbarung",
            "dienste",
            "richtlinie",
            "bedingungen",
            "nutzung",
        ],
    ),
    rule!(
        "model_switch",
        "model_option",
        &[
            "gpt",
            "o3",
            "o4",
            "claude",
            "sonnet",
            "opus",
            "haiku",
            "deepseek",
            "reasoner",
            "kimi",
            "moonshot",
            "mistral",
            "mixtral",
            "gemini",
            "flash",
            "qwen",
            "max",
            "plus",
            "turbo",
            "glm",
            "llama",
            "perplexity",
            "sonar",
        ],
        &[
            "modell wählen",
            "model selector",
            "switch model",
            "change model"
        ],
        &["option", "menuitem", "radio"],
    ),
    rule!(
        "projects",
        "projects_button",
        &[
            "projekte",
            "projects",
            "arbeitsbereiche",
            "workspaces",
            "projektübersicht",
            "projektuebersicht",
        ],
        &[],
    ),
    rule!(
        "file_attach",
        "attach_button",
        &[
            "datei",
            "dateien",
            "anhängen",
            "anhaengen",
            "hinzufügen",
            "hinzufuegen",
            "attach",
            "upload",
            "hochladen",
        ],
        &["tool"],
    ),
    rule!(
        "voice_input",
        "voice_input_button",
        &[
            "mikrofon",
            "spracheingabe",
            "diktiermodus",
            "voice input",
            "diktieren",
        ],
        &[],
    ),
    rule!(
        "voice_mode",
        "voice_mode_button",
        &[
            "sprachmodus",
            "voice mode",
            "sprachdialog",
            "sprachmodus verwenden",
        ],
        &[],
    ),
    rule!(
        // Kein Capability-Key im Katalog: `consent_reject_button` ist ein
        // reiner Dialog-Selektor fuer `dismiss_consent`, kein Level-Faehigkeit.
        // Der capability_key bleibt dennoch ein gueltiges Katalog-Mitglied,
        // damit die Deutung typgleich bleibt.
        "chat",
        "consent_reject_button",
        &[
            "nur notwendige",
            "ablehnen",
            "reject all",
            "tout refuser",
            "nur notwendige cookies",
            "nicht akzeptieren",
        ],
        &["alle", "zulassen", "akzeptieren", "accept"],
    ),
];
