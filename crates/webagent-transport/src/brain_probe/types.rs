//! Core probe data types: candidates, proposals, text candidates, verdicts.

use serde::Deserialize;

/// Ein im DOM gefundenes Bedienelement, noch ohne Deutung.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Candidate {
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub aria_label: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub test_id: String,
    #[serde(default)]
    pub id: String,
    /// Klassennamen — fuer Discovery von Bedienelementen ohne Text/role (z.B.
    /// kimi's Modell-Picker, ein `div[class*=...]` ohne aria-label).
    #[serde(default)]
    pub class: String,
    /// `title`-Attribut (Tooltip), oft die einzige Beschriftung eines Icon-Buttons.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub contenteditable: bool,
    /// Deaktiviert (`disabled`- oder `aria-disabled`-Attribut). Ein
    /// deaktivierter Knopf ist ein Hinweis, kein Abfall: deepseeks Send-Button
    /// traegt bei leerem Composer `ds-button--disabled` — der Zustand wird
    /// mitgeschrieben, das Element nicht verschwiegen.
    #[serde(default)]
    pub disabled: bool,
    /// Sichtbar und bedienbar — unsichtbare Treffer sind Rauschen.
    #[serde(default)]
    pub visible: bool,
    /// Lage und Größe im Viewport. Nicht als Selektor gedacht, sondern als
    /// **Identität** für Vergleiche zwischen zwei Abzügen: Oberflächen wie
    /// deepseek rendern Dutzende `div[role=button]` mit identischer Klasse und
    /// ohne jedes Label — da ist die Position das Einzige, was sie
    /// unterscheidbar macht. Genau das braucht die Suche nach dem Stop-Knopf,
    /// der sich nur dadurch auszeichnet, dass er während der Generierung
    /// erscheint und danach verschwindet.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub w: i32,
    #[serde(default)]
    pub h: i32,
}

impl Candidate {
    /// Alle Beschriftungsquellen zusammen, kleingeschrieben.
    ///
    /// Bewusst zusammengefasst: mal steht die Bedeutung im `aria-label`, mal im
    /// sichtbaren Text, mal nur im `data-testid`. Wer nur eine Quelle prueft,
    /// findet je nach Brain die Haelfte nicht.
    pub(crate) fn haystack(&self) -> String {
        // Trennzeichen vereinheitlichen: Maschinen-Kennungen schreiben
        // `new-chat-button` oder `send_message`, Menschen „new chat". Ohne
        // diese Umschrift greift kein einziges mehrwortiges Muster auf einem
        // `data-testid` — chatgpts `data-testid='new-chat-button'` ist genau
        // dieser Fall und war beim ersten Wurf ein stiller Fehlschlag.
        format!(
            "{} {} {} {} {} {} {}",
            self.aria_label,
            self.text,
            self.test_id,
            self.id,
            self.placeholder,
            self.class,
            self.title
        )
        .to_lowercase()
        .replace(['-', '_', '.'], " ")
    }
}

/// Vorschlag: dieser Selektor bedient diese Faehigkeit.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// Schluessel aus [`webagent_core::capability::CATALOG`], z.B. `deep_research`.
    pub capability_key: &'static str,
    /// Schluessel in der Selektor-JSON, z.B. `deep_research_toggle`.
    pub selector_key: &'static str,
    /// Vorgeschlagener Selektor.
    pub selector: String,
    /// 0..100. Ein `data-testid` ist verlaesslicher als ein Textfund.
    pub confidence: u8,
    /// War das Element zum Scan-Zeitpunkt deaktiviert? Ein deaktivierter Knopf
    /// ist kein Nicht-Fund — nur nicht bedienbar, bis der Zustand kippt. Der
    /// Zustand gehoert in den Vorschlag, sonst faellt der Send-Button eines
    /// leeren Composer (deepseek: `ds-button--disabled`) aus jeder Auswertung.
    pub disabled: bool,
    /// Woran es erkannt wurde — fuer die Nachpruefung durch einen Menschen.
    pub evidence: String,
}
