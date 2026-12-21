//! Shared clap Args for `ask` / `run` / `relay` (T-1032).
//!
//! Field duplicates between the three entry points collapse into flattenable
//! structs so dual match arms in `main` can take typed bags instead of long
//! inline field lists.

use clap::Args;
use std::path::PathBuf;

/// Brain + headless — shared by auto and chat paths.
#[derive(Args, Debug, Clone)]
pub struct BrainHeadlessArgs {
    /// Brain-Backend (z.B. chatgpt, claude, deepseek); `auto` waehlt je Aufgabe
    #[arg(long, default_value = "auto")]
    pub brain: String,

    /// Headless-Browser (Standard: sichtbar)
    #[arg(long)]
    pub headless: bool,
}

/// Chat-Turn extras shared by `ask --chat` and `relay`.
#[derive(Args, Debug, Clone)]
pub struct ChatTurnArgs {
    /// Maschinenlesbare Ausgabe
    #[arg(long)]
    pub json: bool,

    /// Timeout in Sekunden (0 = Default)
    #[arg(long, default_value = "0")]
    pub timeout: f64,

    /// Zielmodell vor dem Chat-Turn
    #[arg(long)]
    pub model: Option<String>,

    /// Nachricht aus Datei statt CLI-Text
    #[arg(long)]
    pub message_file: Option<String>,
}

/// Auto-Pfad: Resume / Cycles / Memory (Ask + Run).
#[derive(Args, Debug, Clone)]
pub struct AutoRunCoreArgs {
    /// Run-ID fortsetzen
    #[arg(long)]
    pub resume: Option<String>,

    /// Maximale Anzahl an Zyklen
    #[arg(long, default_value = "100")]
    pub max_cycles: u32,

    /// Aufgabe ohne alte Run-Episoden und Wiki-Kontext starten
    #[arg(long)]
    pub no_memory: bool,
}

/// Claim/Proof-Flags — bleiben nur auf dem `run`-Alias.
#[derive(Args, Debug, Clone)]
pub struct RunClaimArgs {
    /// Claim nach einem erfolgreichen Run nur mit vorhandenem Beleg abschließen
    #[arg(long, requires = "proof_path")]
    pub complete_task: Option<String>,

    /// Konkrete Belegdatei für --complete-task
    #[arg(long)]
    pub proof_path: Option<PathBuf>,

    /// Abschluss-Receipt (JSON, Acceptance-Version 1)
    #[arg(long, requires = "complete_task")]
    pub completion_receipt: Option<PathBuf>,

    /// Task offiziell claimen
    #[arg(long)]
    pub acquire_task: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub struct RunArgs {
    #[command(flatten)]
    pub session: BrainHeadlessArgs,

    /// Benutzeraufgabe
    #[arg(long)]
    pub task: String,

    #[command(flatten)]
    pub auto: AutoRunCoreArgs,

    #[command(flatten)]
    pub claim: RunClaimArgs,
}

#[derive(Args, Debug, Clone)]
pub struct AskArgs {
    #[command(flatten)]
    pub session: BrainHeadlessArgs,

    /// Benutzeraufgabe (bei `--chat` + `--message-file` optional/leer)
    #[arg(long, default_value = "")]
    pub task: String,

    /// Autonome Aufgabe (explizit): Controller + Shell, bis `status=done`.
    #[arg(long)]
    pub auto: bool,

    /// Reine Konversation: ein send+wait-Turn, kein Controller/Shell
    #[arg(long, conflicts_with = "auto")]
    pub chat: bool,

    #[command(flatten)]
    pub run: AutoRunCoreArgs,

    #[command(flatten)]
    pub chat_turn: ChatTurnArgs,
}

/// Conversation-Wiederaufnahme — nur auf `relay`.
///
/// Ohne diese Flags bleibt das Verhalten unveraendert (neuer Chat je Relay).
/// Mit `--conversation-url` oder `--resume-last` wird in einer bestehenden
/// Provider-Konversation gesendet; die URL muss zum Provider passen.
///
/// **Strikt vs. lax:** `--conversation-url` und `--resume-last` sind
/// **strikt** — schlaegt das Wiederherstellen fehl, endet der Lauf mit einem
/// Fehler, statt still in einen neuen Chat zu wechseln (der Verlauf waere
/// verloren). `--resume-lax` ist die **ausdrueckliche** Wahl des laxen
/// Verhaltens: die gespeicherte Konversation wird best-effort verwendet, und
/// scheitert das Wiederherstellen, faellt der Lauf in einen neuen Chat
/// zurueck.
#[derive(Args, Debug, Clone)]
pub struct ConversationResumeArgs {
    /// Bestehende Provider-Konversation (URL) verwenden (strikt)
    #[arg(long, conflicts_with_all = ["resume_last", "resume_lax"])]
    pub conversation_url: Option<String>,

    /// Zuletzt gespeicherte Conversation-URL des Brains verwenden (strikt)
    ///
    /// Schliesst sich mit `--resume-lax` aus: strikt und lax sind
    /// widerspruechliche Wahlen, keine kombinierbaren Optionen.
    #[arg(long, conflicts_with = "resume_lax")]
    pub resume_last: bool,

    /// Laxer Resume: gespeicherte Conversation best-effort verwenden
    ///
    /// Nutzt die gespeicherte Conversation-URL des Brains, faellt aber bei
    /// fehlgeschlagenem Wiederherstellen in einen neuen Chat zurueck (der
    /// Verlauf kann verloren gehen). Ohne dieses Flag ist ein Resume strikt.
    /// Ersetzt `--resume-last` (die beiden schliessen sich aus).
    #[arg(long)]
    pub resume_lax: bool,
}

#[derive(Args, Debug, Clone)]
pub struct RelayArgs {
    #[command(flatten)]
    pub session: BrainHeadlessArgs,

    #[arg(long, default_value = "")]
    pub message: String,

    #[command(flatten)]
    pub chat_turn: ChatTurnArgs,

    #[command(flatten)]
    pub conversation: ConversationResumeArgs,
}
