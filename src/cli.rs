//! CLI-Oberflaeche: Befehlsstruktur und Argumente.
//!
//! Bewusst getrennt von `main.rs`: dort standen 2577 Zeilen Code gegen 18
//! Zeilen Test, und ueber 580 davon waren reine clap-Deklarationen. Wer den
//! Ablauf verstehen will, musste sie erst ueberspringen — und ein Brain, das
//! im Benchmark an `main.rs` arbeitet, liest sie jedes Mal mit.

use clap::{Args, Parser, Subcommand};
#[derive(Parser)]
#[command(name = "webagent")]
#[command(version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("WEBAGENT_GIT_HASH"), ")"))]
#[command(about = "Gehirnunabhängiger lokaler Agent (Rust-Port)", long_about = None)]
pub struct Cli {
    /// Verwaiste Runs beim Start nicht automatisch reconciliieren.
    /// Der Check bleibt standardmäßig aktiv; dieses Flag ist für schnelle
    /// Teststarts und laufende Diagnose-Sessions gedacht.
    #[arg(long, global = true)]
    pub skip_startup_reconcile: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Autonomen Run starten (kompatibler Alias von `ask --auto`)
    Run {
        /// Brain-Backend (z.B. chatgpt, claude, deepseek); `auto` waehlt je Aufgabe
        #[arg(long, default_value = "auto")]
        brain: String,

        /// Benutzeraufgabe
        #[arg(long)]
        task: String,

        /// Run-ID fortsetzen
        #[arg(long)]
        resume: Option<String>,

        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,

        /// Maximale Anzahl an Zyklen
        #[arg(long, default_value = "100")]
        max_cycles: u32,

        /// Aufgabe ohne alte Run-Episoden und Wiki-Kontext starten
        #[arg(long)]
        no_memory: bool,

        /// Claim nach einem erfolgreichen Run nur mit vorhandenem Beleg abschließen
        #[arg(long, requires = "proof_path")]
        complete_task: Option<String>,

        /// Konkrete Belegdatei für --complete-task
        #[arg(long)]
        proof_path: Option<std::path::PathBuf>,

        /// Abschluss-Receipt (JSON, Acceptance-Version 1) zur Bindung des
        /// Belegs an Run-ID/Commit/Brain — ohne passendes Receipt kein done
        #[arg(long, requires = "complete_task")]
        completion_receipt: Option<std::path::PathBuf>,

        /// Task offiziell claimen (nur wenn im Taskboard `free` und nicht per
        /// claim_lock gesperrt; verhindert Doppel-Claims)
        #[arg(long)]
        acquire_task: Option<String>,
    },

    /// Einheitliche Eingabe: autonomer Run (Default) oder Konversations-Einzelturn.
    /// Nachfolger von `run`/`relay` (beide bleiben kompatible Aliasse).
    Ask {
        /// Benutzeraufgabe
        #[arg(long)]
        task: String,

        /// Brain-Backend (z.B. chatgpt, claude, deepseek); `auto` waehlt je Aufgabe
        #[arg(long, default_value = "auto")]
        brain: String,

        /// Autonome Aufgabe (Default): Controller + Shell, bis `status=done`.
        /// Gegenstueck zu --chat.
        #[arg(long)]
        auto: bool,

        /// Reine Konversation: ein send+wait-Turn, kein Controller/Shell
        #[arg(long, conflicts_with = "auto")]
        chat: bool,

        /// Run-ID fortsetzen (nur --auto)
        #[arg(long)]
        resume: Option<String>,

        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,

        /// Maximale Anzahl an Zyklen (nur --auto)
        #[arg(long, default_value = "100")]
        max_cycles: u32,

        /// Aufgabe ohne alte Run-Episoden und Wiki-Kontext starten (nur --auto)
        #[arg(long)]
        no_memory: bool,

        /// Maschinenlesbare Ausgabe (nur --chat)
        #[arg(long)]
        json: bool,
    },

    /// Sichtbaren Browser oeffnen und auf manuellen Login warten (keine Zugangsdaten-Eingabe).
    /// Einstieg auch: `webagent brain login` (T-1028).
    Login(LoginArgs),

    /// Offscreen-WebView eines laufenden Brains onscreen holen (Login/Captcha).
    /// Spricht bevorzugt die lokale Web-UI/API auf dem gemeinsamen Loopback-Port an.
    /// Einstieg auch: `webagent brain show`.
    Show(ShowHideArgs),

    /// Onscreen-WebView wieder offscreen parken. Einstieg auch: `webagent brain hide`.
    #[command(hide = true)]
    Hide(ShowHideArgs),

    /// Alle Brains einloggen (canonical profiles/<brain>).
    /// Parallel startet pro Brain einen eigenen login-worker-Kindprozess.
    #[command(name = "login-all", hide = true)]
    LoginAll(LoginAllArgs),

    /// Interner Helfer von `login-all --parallel`: loggt EIN Brain ein und
    /// meldet das Ergebnis als `LOGIN_RESULT=<json>` (in die über
    /// `WEBAGENT_LOGIN_WORKER_RESULT` gegebene Tempdatei — Parallel-Modus — oder
    /// auf stdout). Nicht fuer Handaufrufe.
    #[command(name = "login-worker", hide = true)]
    LoginWorker {
        /// Brain-Backend (z.B. chatgpt, claude)
        #[arg(long)]
        brain: String,

        /// Maximale Wartezeit in Sekunden
        #[arg(long, default_value = "300")]
        timeout: u64,

        /// Auch bei positivem Login-Check erneut oeffnen
        #[arg(long)]
        force: bool,
    },

    /// Live-Diagnose: echten Browser oeffnen und Login/Composer/Selektoren pruefen.
    /// Einstieg auch: `webagent check diagnose` (T-1028).
    Diagnose(DiagnoseArgs),

    /// Vollbild-Terminal-Chat (getrennt von Pool-`tui` und zeilenweisem `repl`)
    Chat {
        /// Brain-Backend (z.B. chatgpt, claude); `auto` = Default-Brain
        #[arg(long, default_value = "auto")]
        brain: String,

        /// Headless-Browser
        #[arg(long)]
        headless: bool,

        /// Kein Browser: Echo-Antwort (Tests/Demo)
        #[arg(long)]
        dry_run: bool,
    },

    /// Interaktive REPL: mehrere Aufgaben nacheinander gegen dasselbe Brain
    Repl {
        /// Brain-Backend (z.B. chatgpt, claude, deepseek); `auto` waehlt das Default-Brain
        #[arg(long, default_value = "auto")]
        brain: String,

        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Pokiman: Kern-Ladebuch und Beleg-Pellets auf der Bridge (Savegame in data/play)
    Play {
        /// Brain-Backend (z.B. deepseek); `auto` waehlt das Default-Brain
        #[arg(long, default_value = "deepseek")]
        brain: String,

        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Offline-Preflight je Brain (Selektoren/Profil/letzte Antwort). Live-Browser: `diagnose`.
    /// Einstieg: `webagent check doctor` (Root-Alias bleibt).
    #[command(hide = true)]
    Doctor(DoctorArgs),

    /// Capability-Verifikation: echte Live-Laeufe belegen die Faehigkeiten
    /// (ProofKind-gesteuert, schreibt Belege nach proofs.jsonl).
    /// Einstieg: `webagent check verify`.
    #[command(hide = true)]
    Verify(VerifyArgs),

    /// Zaehl-Spiel: die Brains zaehlen abwechselnd der Reihe nach bis `count`
    /// (Ball wandert im Kreis). Performance- und Zuverlaessigkeitsmass: eine
    /// Sitzung pro Brain, Traces werden als JSON gespeichert und ausgewertet.
    Count {
        /// Nur diese Brains (wiederholbar); leer = alle
        #[arg(long)]
        brain: Vec<String>,

        /// Zielzahl (Standard: 100)
        #[arg(long, default_value_t = 100)]
        count: u32,

        /// Headless statt sichtbar (Standard: sichtbar)
        #[arg(long)]
        headless: bool,
    },
    /// Stale-Locks und verwaiste Runs pruefen (optional --repair).
    /// Einstieg: `webagent check watchdog`.
    #[command(hide = true)]
    Watchdog(WatchdogArgs),

    /// Fehlerursachen vergangener Laeufe klassifizieren: trennt Harness-Fehler
    /// von echter Unfaehigkeit der Brains. Einstieg: `webagent check runs-report`.
    #[command(name = "runs-report", hide = true)]
    RunsReport(RunsReportArgs),

    /// Swarm entwirft ein TUI-Design, stimmt im Ausscheidungsverfahren ab
    /// (kick vote), der Gewinner wird von einem Brain umgesetzt
    #[command(name = "design-vote")]
    DesignVote {
        /// Komma-getrennte Brain-IDs (leer = alle verfuegbaren)
        #[arg(long, default_value = "")]
        brains: String,

        /// Worum es geht (Thema des Designs)
        #[arg(long, default_value = "das Worker-Pool-Dashboard der webagent-TUI")]
        topic: String,

        /// Optionaler Kontext (aktuelles Layout, Randbedingungen)
        #[arg(long, default_value = "")]
        context: String,

        /// Brain, das den Gewinner umsetzt (leer = nur abstimmen, nicht bauen)
        #[arg(long, default_value = "")]
        implement_brain: String,

        /// Headless-Browser
        #[arg(long)]
        headless: bool,
    },

    /// Pre-flight: Profile, Selektoren, Flags (ohne Browser).
    /// Einstieg: `webagent check brains-health`.
    #[command(name = "brains-health", hide = true)]
    BrainsHealth(BrainsHealthArgs),

    /// Offline-Canary: Spec + Selektor-Datei je Brain (kein Browser). Live: `diagnose`.
    /// Einstieg: `webagent check canary`.
    #[command(hide = true)]
    Canary,

    /// Kombinierter Selftest: Doctor + Canary + optional ein Relay-Turn.
    /// Einstieg: `webagent check selftest`.
    #[command(hide = true)]
    Selftest(SelftestArgs),

    /// Einen Bereich der Oberflaeche oeffnen (z.B. projects_button) und den
    /// Wechsel ueber die URL belegen
    Section {
        /// Brain-ID
        #[arg(long)]
        brain: String,
        /// Selektor-Schluessel des Bereichs
        #[arg(long)]
        key: String,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Segmentleiste umschalten (alle Stellungen sichtbar, z.B. deepseeks
    /// Instant/Expert/Vision)
    Mode {
        /// Brain-ID
        #[arg(long)]
        brain: String,
        /// Zu waehlende Stellung (Teilstring)
        #[arg(long)]
        set: String,
        /// Selektor-Schluessel der Stellungen
        #[arg(long, default_value = "mode_option")]
        options: String,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Beliebiges Aufklappmenue lesen oder waehlen (z.B. Denkstufe)
    Menu {
        /// Brain-ID
        #[arg(long)]
        brain: String,
        /// Selektor-Schluessel des Menuebuttons, z.B. reasoning_effort_menu
        #[arg(long)]
        key: String,
        /// Selektor-Schluessel der Eintraege (Default: model_option)
        #[arg(long, default_value = "model_option")]
        options: String,
        /// Zu waehlender Eintrag (Teilstring); ohne Angabe wird nur gelistet
        #[arg(long)]
        set: Option<String>,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Eine Option umschalten (z.B. reasoning_toggle, web_search_toggle) und
    /// belegen, dass sich der Zustand wirklich geaendert hat
    Toggle {
        /// Brain-ID
        #[arg(long)]
        brain: String,
        /// Selektor-Schluessel der Option
        #[arg(long)]
        option: String,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Bilderwand: alle Brains nebeneinander in einem Fenster, wie mehrere
    /// TV-Kanaele gleichzeitig
    Wall {
        /// Sekunden zwischen zwei Aufnahmerunden
        #[arg(long, default_value_t = 30)]
        interval: u64,
        /// Nur eine Runde aufnehmen und beenden
        #[arg(long)]
        once: bool,
        /// Nur diese Brains (mehrfach angebbar); ohne Angabe alle
        #[arg(long)]
        brain: Vec<String>,
    },

    /// Modelle eines Brains auflisten oder umschalten (mit Nachpruefung, dass
    /// der Wechsel wirklich griff)
    Model {
        /// Brain-ID
        #[arg(long)]
        brain: String,
        /// Zu waehlendes Modell (Teilstring genuegt); ohne Angabe wird nur gelistet
        #[arg(long)]
        set: Option<String>,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Nimmt die Oberflaeche eines Brains als PNG auf (Vorlage fuer die
    /// Faehigkeits-Vermessung: was im DOM keinen Namen hat, ist im Bild sichtbar)
    Shot {
        /// Brain-ID; ohne Angabe werden alle aufgenommen
        #[arg(long)]
        brain: Option<String>,
        /// Zielverzeichnis (Default: <stable_root>/data/shots)
        #[arg(long)]
        out: Option<String>,
        /// Vor der Aufnahme diesen Selektor-Schluessel anklicken, z.B.
        /// `model_menu` — ein geschlossenes Menue zeigt seine Eintraege nicht.
        /// Verschachtelte Menues als Kette: `model_menu > effort_submenu`
        #[arg(long)]
        open: Option<String>,
        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Vermisst die Oberflaeche eines Brains im echten DOM und traegt die
    /// gefundenen Optionen als `ui_options` ein (der Nenner des Levels)
    Survey {
        /// Brain-ID; ohne Angabe werden alle vermessen
        #[arg(long)]
        brain: Option<String>,
        /// Ergebnis in die Nutzer-Selektordatei schreiben statt nur anzeigen
        #[arg(long)]
        write: bool,
        /// Vor der Vermessung diesen Selektor-Schluessel anklicken (z.B.
        /// model_menu). Verschachtelte Menues als Kette:
        /// `model_menu > effort_submenu`
        #[arg(long)]
        open: Option<String>,

        /// Rohe Beschriftungen aller gefundenen Bedienelemente ausgeben
        #[arg(long)]
        dump: bool,

        /// Headless ausfuehren (Default: sichtbar)
        #[arg(long)]
        headless: bool,
    },

    /// Oberflaechen-Analyse wie die Link-Analyse in JDownloader: oeffnet eine
    /// Chat-URL, sammelt die Bedienelemente ein und deutet sie als
    /// Selektoren-Vorschlaege. Mit `--write` wird das Brain automatisch
    /// eingebunden: Selektoren-Datei schreiben + als Custom-Brain registrieren.
    Probe {
        /// URL des zu analysierenden Chats (neuer Brain) oder ohne URL ueber
        /// `--brain` ein bestehendes Brain nachvermessend pruefen
        #[arg(long)]
        url: Option<String>,
        /// Brain-ID für die Selektoren-Datei (Default: aus URL abgeleitet)
        #[arg(long)]
        brain_id: Option<String>,
        /// Bestehendes Brain nachvermessend pruefen (Featureliste auffuellen)
        #[arg(long)]
        brain: Option<String>,
        /// Ergebnis schreiben: `selectors/<id>.json` + Custom-Brain registrieren
        #[arg(long)]
        write: bool,
        /// Vorschlaege live nachpruefen (Zustandsbeleg, kann Zeit kosten)
        #[arg(long)]
        verify: bool,
        /// Nach dem ersten Scan diesen Vorschlag anklicken und erneut scannen
        /// (z.B. `model_menu`, damit die Menue-Eintraege sichtbar werden)
        #[arg(long)]
        open: Option<String>,
        /// Rohe DOM-Kandidaten ausgeben (fuer die Analyse von Fehlfunden)
        #[arg(long)]
        dump: bool,

        /// TEXTCONTAINER statt Bedienelemente auflisten — die Kandidaten fuer
        /// `assistant_message`.
        ///
        /// Der normale Scan sieht nur Interaktives; ein Antwortbereich ist
        /// nichts davon und blieb deshalb fuer jedes Brain unsichtbar. Am
        /// sinnvollsten zusammen mit `--generating`, damit ueberhaupt eine
        /// Antwort auf der Seite steht.
        #[arg(long)]
        dump_text: bool,
        /// Waehrend einer laufenden Generierung scannen: sendet eine Probe und
        /// scannt erst, wenn die Antwort laeuft. Noetig fuer `stop_button` —
        /// den gibt es im Ruhezustand nicht. Schreibt eine echte Nachricht.
        #[arg(long)]
        generating: bool,
        /// Stop-Knopf ueber sein VERSCHWINDEN finden: scannt waehrend der
        /// Generierung und danach und meldet, was nur waehrenddessen da war.
        /// Fuer Oberflaechen ohne Label/Text/id an den Bedienelementen
        /// (deepseek). Schreibt eine echte Nachricht und wartet die ganze
        /// Antwort ab.
        #[arg(long)]
        stop_diff: bool,
        /// Headless ausfuehren (Default: sichtbar; beim ersten Mal fuer den Login
        /// sichtbar lassen)
        #[arg(long)]
        headless: bool,
    },
    /// Quest-Liste und Fortschritt anzeigen
    Quests {
        /// Maschinenlesbar statt Konsolenansicht
        #[arg(long)]
        json: bool,
    },

    /// Misst je Brain die zulaessige Eingabelaenge und merkt sie sich dauerhaft
    MeasureLimits {
        /// Brains als CSV (leer = alle verfuegbaren)
        #[arg(long, default_value = "")]
        brains: String,
        #[arg(long)]
        headless: bool,
        /// Auch bereits gemessene Brains erneut messen
        #[arg(long)]
        force: bool,
        /// Erste Probengroesse in Zeichen
        #[arg(long, default_value_t = 100_000)]
        start: usize,
        /// Obergrenze: wird sie angenommen, gilt der Wert als untere Schranke
        #[arg(long, default_value_t = 2_000_000)]
        ceiling: usize,
        /// Genauigkeit der Intervallschachtelung in Zeichen
        #[arg(long, default_value_t = 10_000)]
        tolerance: usize,
    },

    /// Einzelner send+wait-Turn (kompatibler Alias von `ask --chat`)
    Relay {
        /// Brain-Backend (z.B. chatgpt, claude, deepseek); `auto` waehlt je Aufgabe
        #[arg(long, default_value = "auto")]
        brain: String,
        #[arg(long, default_value = "")]
        message: String,
        /// Nachricht aus einer Datei lesen statt aus dem Argument.
        ///
        /// Windows kappt die Kommandozeile bei rund 32.000 Zeichen. Ohne diese
        /// Option laesst sich gar nicht messen, wie lange Eingaben eine
        /// Oberflaeche annimmt — der Start scheitert vorher mit
        /// "Der Dateiname oder die Erweiterung ist zu lang".
        #[arg(long)]
        message_file: Option<String>,
        #[arg(long)]
        headless: bool,
        #[arg(long, default_value = "0")]
        timeout: f64,
        /// Maschinenlesbare JSON-Ausgabe (brain/ok/answer/latency_ms/reason)
        #[arg(long)]
        json: bool,
        /// Zielmodell in derselben Sitzung umschalten, bevor die Frage rausgeht.
        ///
        /// Ohne diese Option gilt das Standardmodell des Brains. Mit dieser
        /// Option bleibt der Wechsel UND die Frage in einer Sitzung — ein
        /// Wechsel in einem separaten Browserlauf wuerde aufs Standardmodell
        /// zurueckfallen und die Frage liefe mit dem falschen Modell.
        #[arg(long)]
        model: Option<String>,
    },

    /// Multi-Brain-Swarm (Relay je Brain + Synthese). Default menschenlesbar; `--json` fuer CLI-Anbindung.
    Swarm {
        /// Aufgabe / Prompt an alle Brains
        #[arg(long)]
        message: String,
        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,
        /// Timeout pro Brain in Sekunden (0 = Default)
        #[arg(long, default_value = "0")]
        timeout: f64,
        /// Komma-getrennte Brain-IDs (leer = alle verfuegbaren)
        #[arg(long, default_value = "")]
        brains: String,
        /// Maschinenlesbares JSON (pro Brain + synthesis)
        #[arg(long)]
        json: bool,
    },

    /// Autonomer bot2bot-Worker (intern; Root-Hilfe ausgeblendet, Aufruf bleibt).
    #[command(name = "bot2bot-worker", hide = true)]
    Bot2BotWorker {
        /// Brain-Backend (z.B. deepseek)
        #[arg(long)]
        brain: String,
        /// Ein Durchlauf statt Endlos-Loop
        #[arg(long)]
        once: bool,
        /// Poll-Intervall in Sekunden
        #[arg(long, default_value = "30")]
        poll_secs: u64,
        /// Maximale Controller-Zyklen
        #[arg(long, default_value = "100")]
        max_cycles: u32,
        /// Headless-Browser
        #[arg(long)]
        headless: bool,
    },

    /// Worker-Pool-Manager (Teil 1): haelt N aktive bot2bot-Worker (je ein
    /// eigener Kindprozess) am Leben, Failover bei Crash (Brain -> unavailable,
    /// naechster Reserve-Brain promoviert). Status pro Brain in pool_state.json
    /// (available/active/unavailable, extern re-flaggbar).
    #[command(name = "workers")]
    Workers {
        /// Anzahl gleichzeitig aktiver Worker (Default 2 -> 6 Reserve bei 8 Brains)
        #[arg(long, default_value = "2")]
        active: usize,

        /// Komma-getrennte Brain-IDs (leer = alle verfuegbaren mit Profil)
        #[arg(long, default_value = "")]
        brains: String,

        /// Poll-Intervall der Supervisor-Schleife in Sekunden
        #[arg(long, default_value = "10")]
        poll_secs: u64,

        /// Headless-Browser fuer die Worker-Kindprozesse
        #[arg(long)]
        headless: bool,
    },

    /// Lokale Web-UI (Default ohne Subcommand). Mit `--api` zusaetzlich `/v1/*`.
    #[command(name = "ui")]
    Ui {
        /// Bind-Adresse (nur Loopback)
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,

        /// Gemeinsamer Loopback-Port (Web-UI und API-Rolle)
        #[arg(long, default_value_t = webagent::web_ui::DEFAULT_PORT)]
        port: u16,

        /// Systembrowser nicht oeffnen
        #[arg(long)]
        no_open: bool,

        /// OpenAI-/Anthropic-kompatible /v1/*-Rolle auf demselben Port aktivieren
        #[arg(long)]
        api: bool,

        /// Name der Umgebungsvariable mit dem lokalen Bearer-Token (nur --api)
        #[arg(long, default_value = "WEBAGENT_API_KEY")]
        api_key_env: String,

        /// Standard-Brain fuer den Modell-Alias `webagent` (nur --api)
        #[arg(long, default_value = "chatgpt")]
        brain: String,

        /// Optionales Zeitlimit fuer den einzelnen Browser-Inference-Turn (nur --api)
        #[arg(long)]
        timeout_secs: Option<f64>,

        /// Browser ohne sichtbares Fenster ausfuehren (nur --api)
        #[arg(long)]
        headless: bool,

        /// T-961: tool_choice=auto serverseitig zu required eskalieren (nur --api).
        /// Achtung: erzwingt einen Werkzeugaufruf pro Turn und verhindert damit
        /// eine Textabschlussantwort im Werkzeugloop.
        #[arg(long)]
        auto_tool_choice_required: bool,
    },

    /// Pool/Wand/Bench-TUI. Ohne Subcommand startet `webagent` die Web-UI;
    /// `webagent tui` bleibt diese Pool-Wand (Legacy).
    #[command(name = "tui")]
    Tui {
        /// Zielanzahl gleichzeitig aktiver Worker (Default 2)
        #[arg(long, default_value = "2")]
        active: usize,

        /// Komma-getrennte Brain-IDs (leer = alle verfuegbaren mit Profil)
        #[arg(long, default_value = "")]
        brains: String,

        /// Poll-Intervall der Supervisor-Schleife in Sekunden
        #[arg(long, default_value = "5")]
        poll_secs: u64,

        /// Headless-Browser fuer die Worker-Kindprozesse
        #[arg(long)]
        headless: bool,

        /// Nach dieser Laufzeit (Sekunden) regulaer beenden, als haette jemand
        /// `q` gedrueckt — inklusive Pool-Shutdown und Write-back ins
        /// Master-Profil. 0 = laeuft bis zur Eingabe.
        ///
        /// Ohne das ist der Rueckweg ins Master ueberhaupt nicht ohne Hand am
        /// Terminal erreichbar: `shutdown_with_result` hat genau einen
        /// Aufrufer, und der sitzt hinter der Tastenabfrage. Die Datei-IPC
        /// (`pool_control.json`) hilft nicht — ihr `stop` beendet den
        /// Worker-Supervisor, nicht die TUI-Schleife (gemessen 2026-08-23).
        #[arg(long, default_value = "0")]
        run_secs: u64,

        /// Startet beim Öffnen der TUI sofort diesen Benchmark-Argumentstring.
        ///
        /// Der Wert beginnt selbst mit `--`, deshalb MUSS die Gleichheitszeichen-
        /// Form benutzt werden — mit Leerzeichen haelt clap den Wert fuer ein
        /// weiteres Argument und bricht ab:
        /// `--benchmark="--rounds 1 --suggestions 3 --harvest"`
        #[arg(long)]
        benchmark: Option<String>,

        /// Ansicht, mit der die TUI startet: `session`, `workers`, `bench`,
        /// `capabilities` oder `config`.
        ///
        /// Ohne Angabe entscheidet der Kontext (mit `--benchmark` startet sie
        /// im Ereignisstrom, sonst im Worker-Dashboard). Explizit gesetzt,
        /// laesst sich jede Ansicht ohne Tastendruck oeffnen — noetig fuer
        /// automatisierte Abnahme per Screenshot.
        ///
        /// Die Liste hier muss zu `tui_state::parse_view` passen. Sie lief
        /// schon einmal auseinander: parse_view kannte vier Ansichten, clap
        /// liess zwei zu — die beiden anderen waren ueber die Kommandozeile
        /// unerreichbar, ohne dass irgendetwas gemeckert haette.
        #[arg(long, value_parser = ["session", "workers", "bench", "capabilities", "config"])]
        view: Option<String>,

        /// ratatui-TUI erzwingen, auch wenn stdout kein Terminal ist
        /// (z.B. fuer Launch aus opencode oder anderen Kontexten)
        #[arg(long)]
        force_tui: bool,
    },

    /// First-run setup: Brain-Auswahl und optional Login-Hinweise.
    /// Einstieg: `webagent brain oobe`.
    #[command(hide = true)]
    Oobe(OobeArgs),

    /// Autoresearch: messbare Metrik autonom verbessern. Einstieg: `webagent dev autoresearch`.
    #[command(hide = true)]
    Autoresearch(AutoresearchArgs),

    /// Swarm-Selbstbewertung (Prioritätsfindung, kein Modify-Loop).
    /// Einstieg: `webagent dev autoresearch-self`.
    #[command(name = "autoresearch-self", hide = true)]
    AutoresearchSelf(AutoresearchSelfArgs),

    /// Code-Benchmark: vote-driven objektiver Code-Kompetenz-Score. Der Schwarm
    /// stimmt über den nächsten Verbesserungsschritt ab; jedes Brain baut den
    /// Sieger sequenziell, gemessen wird hart (Compiler + Tests, kein Selbst-Report).
    Benchmark {
        /// Brains als CSV (Standard: alle registrierten)
        #[arg(long)]
        brains: Option<String>,

        /// Anzahl Abstimm-/Bau-Runden
        #[arg(long, default_value = "1")]
        rounds: usize,

        /// Vorschläge je Brain in der Sammelphase
        #[arg(long, default_value = "10")]
        suggestions: usize,

        /// Harte Obergrenze der Repair-Iterationen je Brain. Frueher gestoppt
        /// wird ueber --stall-limit, sobald kein Fortschritt mehr kommt
        #[arg(long, default_value = "20")]
        max_iterations: u32,

        /// Reines Messgeraet: bestandenen Brain-Code verwerfen statt ihn
        /// einzuspielen und zu committen (Standard ist ernten)
        #[arg(long)]
        no_harvest: bool,

        /// Ausklappen: jeden Schritt (Shell-Kommandos, Datei-Aktionen,
        /// Brain-Antworten) als eigene Zeile zeigen, nicht nur den aktuellen
        /// in der mitlaufenden Zeile
        #[arg(long)]
        verbose: bool,

        /// Wie viele Brains beim Sammeln und Abstimmen gleichzeitig befragt
        /// werden (Bauen bleibt sequenziell)
        #[arg(long, default_value = "4")]
        parallel: usize,

        /// Nach wie vielen Iterationen ohne Fortschritt ein Brain aufgibt und
        /// die Aufgabe an das naechste weitergereicht wird
        #[arg(long, default_value = "3")]
        stall_limit: u32,

        /// Wie oft eine Aufgabe hoechstens weitergereicht wird
        #[arg(long, default_value = "2")]
        max_handoffs: usize,

        /// Lint-Tor fuer die Ernte: geernteter Code muss auch hier gruen sein
        /// (leer = kein Lint-Gate)
        #[arg(long, default_value = "cargo clippy --all-targets -- -D warnings")]
        lint_eval: String,

        /// Eval-Kommando „baut es?"
        #[arg(long, default_value = "cargo build --lib")]
        build_eval: String,

        /// Eval-Kommando „Tests grün?"
        #[arg(long, default_value = "cargo test --lib")]
        test_eval: String,

        /// Arbeitsverzeichnis (Standard: Repo-Root)
        #[arg(long)]
        workdir: Option<String>,

        /// Headless-Browser (Standard: sichtbar)
        #[arg(long)]
        headless: bool,

        /// Endlos-Schleife: nach der letzten Runde sofort neu starten
        #[arg(long)]
        loop_forever: bool,
    },

    /// Read-only gate for autonomous maintenance. Einstieg: `webagent check maintenance-check`.
    #[command(name = "maintenance-check", hide = true)]
    MaintenanceCheck(MaintenanceCheckArgs),

    /// Master-Profil aus Pool-Kopie zurueckspielen (Rettungsweg; Hilfe ausgeblendet).
    #[command(name = "sync-master", hide = true)]
    SyncMaster,

    /// Versionierten Zielvertrag lokal verwalten. Einstieg: `webagent dev goal`.
    #[command(hide = true)]
    Goal {
        #[command(subcommand)]
        command: GoalCommands,
    },

    /// Aktive Arbeitsscheiben des lokalen Zielvertrags verwalten. Einstieg: `webagent dev plan`.
    #[command(hide = true)]
    Plan {
        #[command(subcommand)]
        command: PlanCommands,
    },

    /// Lokale OpenAI-/Anthropic-kompatible Provider-Bridge (`api serve` = `ui --api --no-open`).
    Api {
        #[command(subcommand)]
        command: ApiCommands,
    },

    /// Alias fuer `api serve` (ein Listener, gemeinsamer Port).
    Serve(ApiServeArgs),

    /// Lokale Registry und Free-only-Entscheidungen fuer optionale Cloud-Textchats.
    /// Einstieg: `webagent dev cloud`.
    #[command(hide = true)]
    Cloud {
        #[command(subcommand)]
        command: CloudCommands,
    },

    /// Pruefungen und Belege (T-1005/T-1028). Root-Namen bleiben Aliasse.
    ///
    /// Orientierung: `doctor`/`brains-health`/`canary` = offline; `diagnose` = Live-Browser;
    /// `selftest` = Doctor+Canary (+optional live); `verify` = Capability-Belege;
    /// `watchdog` = Locks/Runs; `runs-report`/`maintenance-check` = Auswertung/Gate.
    Check {
        #[command(subcommand)]
        command: CheckCommands,
    },

    /// Brain-Zugang, Profile, Login (T-1005/T-1028). Root-Namen bleiben Aliasse.
    Brain {
        #[command(subcommand)]
        command: BrainCommands,
    },

    /// Dev/Advanced: Ziele, Cloud, Autoresearch (T-1005/T-1028).
    /// `tui`/`benchmark`/`design-vote` bleiben vorerst Root-Aliasse (run-Gruppe deferred).
    #[command(visible_alias = "advanced")]
    Dev {
        #[command(subcommand)]
        command: DevCommands,
    },
}

/// Argumente des `autoresearch`-Subcommands (Spec: docs/AUTORESEARCH_PLAN.md §6).

#[derive(Subcommand, Debug, Clone)]
pub enum CloudCommands {
    /// Listet die versionierte lokale Cloud-Registry ohne Netz- oder Providerzugriff.
    List,
    /// Durchsucht die lokale Registry und erklaert jede Trefferentscheidung.
    Search {
        #[arg(long, default_value = "custom")]
        profile: String,
        #[arg(long, default_value = "")]
        query: String,
        /// Erlaubt Modelle mit explizit bestaetigten Credits; Standard bleibt Free-only.
        #[arg(long)]
        allow_credits: bool,
    },
    /// Zeigt fuer einen Registry-Eintrag die konkrete Routerentscheidung.
    Decide {
        #[arg(long)]
        model_id: String,
        /// Erlaubt Modelle mit explizit bestaetigten Credits; Standard bleibt Free-only.
        #[arg(long)]
        allow_credits: bool,
    },
    /// Demonstriert den lokalen Adaptervertrag ohne Netz- oder Providerzugriff.
    MockStream {
        #[arg(long)]
        prompt: String,
    },
    /// Fuehrt genau einen Turn ueber die bestehende WebView-OAuth-Session aus.
    /// Kein API-Key, kein Token-Argument: die Sitzung liegt im Nutzerprofil.
    WebViewStream {
        /// Brain, dessen angemeldete WebView-Session verwendet wird.
        #[arg(long)]
        brain: String,
        #[arg(long)]
        prompt: String,
        /// Browser ohne sichtbares Fenster ausfuehren (Default: sichtbar).
        #[arg(long)]
        headless: bool,
        /// T-940: nur lesende CDP-Netzwerkbeobachtung fuer diesen Turn beilegen.
        /// URLs werden auf `scheme://host` redaktiert; keine Interception.
        #[arg(long)]
        net_trace: bool,
    },
}

/// Gemeinsame Flags fuer `api serve` und Root-Alias `serve` (T-1027).
#[derive(Args, Debug, Clone)]
pub struct ApiServeArgs {
    /// Lokale Bind-Adresse; nur Loopback-Adressen werden akzeptiert.
    #[arg(long, default_value = "127.0.0.1")]
    pub bind: String,
    /// TCP-Port des lokalen Dienstes (gemeinsam mit der Web-UI).
    #[arg(long, default_value_t = webagent::web_ui::DEFAULT_PORT)]
    pub port: u16,
    /// Standard-Brain fuer den Modell-Alias `webagent`.
    /// Default bleibt `chatgpt` (stabiler Katalog-Alias). Ops/Spielewiese setzen
    /// bewusst `--brain auto` (Router); kein stiller Prod-Default-Wechsel (T-1028).
    #[arg(long, default_value = "chatgpt")]
    pub brain: String,
    /// Optionales Zeitlimit fuer den einzelnen Browser-Inference-Turn.
    #[arg(long)]
    pub timeout_secs: Option<f64>,
    /// Browser ohne sichtbares Fenster ausfuehren.
    #[arg(long)]
    pub headless: bool,
    /// Veraltet: sichtbare Fenster. Lieber `--headless` weglassen. Warnt auf stderr.
    #[arg(long)]
    pub debug: bool,
    /// Name der Umgebungsvariable mit dem lokalen Bearer-Token.
    #[arg(long, default_value = "WEBAGENT_API_KEY")]
    pub api_key_env: String,
    /// T-961: tool_choice=auto serverseitig zu required eskalieren.
    /// Erzwingt einen Werkzeugaufruf pro Turn; eine Textabschlussantwort
    /// im Werkzeugloop ist dann nicht mehr moeglich.
    #[arg(long)]
    pub auto_tool_choice_required: bool,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ApiCommands {
    /// Startet die Bridge-Rolle (`ui --api --no-open`); gemeinsamer Port, 8787 historisch.
    /// `--brain` Default `chatgpt`; fuer Router explizit `--brain auto` (ensure-bridge).
    Serve(ApiServeArgs),
}

/// Offline-/Live-Pruefungen (Gruppe `check`, T-1028).
#[derive(Subcommand, Debug, Clone)]
pub enum CheckCommands {
    /// Live-Diagnose mit Browser (Login/Composer/Selektoren).
    Diagnose(DiagnoseArgs),
    /// Offline-Preflight: Selektoren, Profil-Lock, letzte Antwort.
    Doctor(DoctorArgs),
    /// Stale-Locks und verwaiste Runs (optional --repair).
    Watchdog(WatchdogArgs),
    /// Profile/Selektoren/Flags ohne Browser.
    #[command(name = "brains-health")]
    BrainsHealth(BrainsHealthArgs),
    /// Spec + Selektor-Datei je Brain (kein Browser).
    Canary,
    /// Doctor + Canary (+ optional Relay-Turn).
    Selftest(SelftestArgs),
    /// Read-only Maintenance-Gate.
    #[command(name = "maintenance-check")]
    MaintenanceCheck(MaintenanceCheckArgs),
    /// Harness- vs. Brain-Fehler in Run-Historie.
    #[command(name = "runs-report")]
    RunsReport(RunsReportArgs),
    /// Live Capability-Belege nach proofs.jsonl.
    Verify(VerifyArgs),
}

/// Brain-Zugang (Gruppe `brain`, T-1028).
#[derive(Subcommand, Debug, Clone)]
pub enum BrainCommands {
    /// Sichtbaren Browser oeffnen und auf manuellen Login warten.
    Login(LoginArgs),
    /// Alle Brains einloggen (canonical profiles).
    #[command(name = "login-all")]
    LoginAll(LoginAllArgs),
    /// Offscreen-WebView onscreen holen.
    Show(ShowHideArgs),
    /// Onscreen-WebView offscreen parken.
    Hide(ShowHideArgs),
    /// First-run setup.
    Oobe(OobeArgs),
    /// Master-Profil aus Pool-Kopie zurueckspielen.
    #[command(name = "sync-master")]
    SyncMaster,
}

/// Dev/Advanced (Gruppe `dev`, Alias `advanced`, T-1028).
#[derive(Subcommand, Debug, Clone)]
pub enum DevCommands {
    /// Autoresearch Modify→Verify→Keep/Discard.
    Autoresearch(AutoresearchArgs),
    /// Swarm-Selbstbewertung ohne Modify-Loop.
    #[command(name = "autoresearch-self")]
    AutoresearchSelf(AutoresearchSelfArgs),
    /// Versionierter Zielvertrag.
    Goal {
        #[command(subcommand)]
        command: GoalCommands,
    },
    /// Aktive Arbeitsscheiben.
    Plan {
        #[command(subcommand)]
        command: PlanCommands,
    },
    /// Lokale Cloud-Registry / Free-only.
    Cloud {
        #[command(subcommand)]
        command: CloudCommands,
    },
}

#[derive(Args, Debug, Clone)]
pub struct DiagnoseArgs {
    /// Brain-Backend (z.B. chatgpt, claude, deepseek)
    #[arg(long)]
    pub brain: String,
    /// Preflight-Timeout in Sekunden (0 = automatisch aus timeouts.rs)
    #[arg(long, default_value_t = 0.0)]
    pub timeout_secs: f64,
    /// Opt-in: nach der Sichtbarkeitspruefung einen echten send+wait-Turn
    /// mit dem Probe-Prompt ausfuehren (hat Nebenwirkungen/tokens)
    #[arg(long)]
    pub send_probe: bool,
    /// Prompt fuer `--send-probe`
    #[arg(long, default_value = "Antworte genau mit: DIAGNOSE_OK")]
    pub probe_prompt: String,
    /// Headless statt sichtbar (Standard: sichtbar)
    #[arg(long)]
    pub headless: bool,
}

#[derive(Args, Debug, Clone)]
pub struct DoctorArgs {
    /// Nur diese Gehirne prüfen (leer = alle)
    #[arg(long)]
    pub brain: Vec<String>,
    /// Maschinenlesbares JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct VerifyArgs {
    /// Nur diese Gehirne pruefen (leer = alle)
    #[arg(long)]
    pub brain: Vec<String>,
    /// Nur diese Faehigkeiten pruefen (wiederholbar); leer = alle
    #[arg(long)]
    pub cap: Vec<String>,
    /// Headless statt sichtbar (Standard: sichtbar)
    #[arg(long)]
    pub headless: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WatchdogArgs {
    /// Bridge-Lock-Root (bot2bot Verzeichnis)
    #[arg(long)]
    pub bot2bot_root: Option<String>,
    /// Profil-Verzeichnis
    #[arg(long)]
    pub profile_dir: Option<String>,
    /// Runs-Verzeichnis (Fallback wenn kein RunStore)
    #[arg(long)]
    pub runs_dir: Option<String>,
    /// Reparieren (Standard: Dry-Run)
    #[arg(long)]
    pub repair: bool,
    /// Maschinenlesbares JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct RunsReportArgs {
    /// Wie viele der juengsten Laeufe betrachtet werden
    #[arg(long, default_value = "20")]
    pub limit: usize,
}

#[derive(Args, Debug, Clone)]
pub struct BrainsHealthArgs {
    /// Leeres Shared-Profil akzeptieren (Exit 0)
    #[arg(long)]
    pub allow_empty_profile: bool,
}

#[derive(Args, Debug, Clone)]
pub struct SelftestArgs {
    /// Echten send+wait-Turn einschliessen (tokens/Nebenwirkungen)
    #[arg(long)]
    pub live: bool,
    /// Maschinenlesbare Ausgabe
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct MaintenanceCheckArgs {
    /// Maschinenlesbares JSON
    #[arg(long)]
    pub json: bool,
    /// Zusätzlich vollständige Test-Suite ausführen
    #[arg(long)]
    pub pytest: bool,
    /// Maximale Testlaufzeit in Sekunden
    #[arg(long, default_value = "600")]
    pub pytest_timeout: f64,
}

#[derive(Args, Debug, Clone)]
pub struct LoginArgs {
    /// Brain-Backend (z.B. chatgpt, claude, deepseek)
    #[arg(long)]
    pub brain: String,
    /// Maximale Wartezeit auf den Login in Sekunden
    #[arg(long, default_value = "300")]
    pub timeout: u64,
    /// Fenster offen halten, auch wenn der Login-Check schon "eingeloggt" meldet.
    /// Noetig, wo die Erkennung zu optimistisch ist (kimi, mistral: Composer ist
    /// auch anonym sichtbar) oder wo nur ein Dialog zu bestaetigen ist (mistral-AGB).
    #[arg(long)]
    pub force: bool,
    /// Login-Kette selbst durchklicken (Anmelden → ggf. Google-SSO → warten),
    /// statt nur auf manuelle Eingabe zu warten. Passwort/2FA bleibt Sache
    /// des Menschen; das Fenster bleibt offen.
    #[arg(long)]
    pub auto: bool,
}

#[derive(Args, Debug, Clone)]
pub struct LoginAllArgs {
    /// Maximale Wartezeit pro Brain in Sekunden
    #[arg(long, default_value = "300")]
    pub timeout: u64,
    /// Auch bei positivem Login-Check erneut oeffnen
    #[arg(long)]
    pub force: bool,
    /// Parallelitaet (0 = sequenziell/Default; 1..=3 = je Brain ein
    /// eigener Kindprozess). Gedeckelt auf 3; bei WEBAGENT_USE_SHARED_BROWSER=1
    /// automatisch sequenziell, weil alle Brains dort in EIN Profil schreiben.
    #[arg(long, default_value = "0")]
    pub parallel: usize,
}

#[derive(Args, Debug, Clone)]
pub struct ShowHideArgs {
    /// Brain-ID (z.B. chatgpt)
    #[arg(long)]
    pub brain: String,
    /// Port der laufenden Web-UI / API-Bridge (Default: gemeinsamer Loopback-Port)
    #[arg(long, default_value_t = webagent::web_ui::DEFAULT_PORT)]
    pub port: u16,
}

#[derive(Args, Debug, Clone)]
pub struct OobeArgs {
    #[arg(long)]
    pub brains: String,
    #[arg(long)]
    pub skip_login: bool,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args, Debug, Clone)]
pub struct AutoresearchSelfArgs {
    /// Vorschläge je Brain (Phase 1)
    #[arg(long, default_value = "10")]
    pub suggestions: usize,
    /// Größe der gerankten Top-Liste (Phase 4)
    #[arg(long, default_value = "10")]
    pub top: usize,
    /// Headless-Browser (Standard: sichtbar)
    #[arg(long)]
    pub headless: bool,
    /// Projektfakten aus dieser Datei statt aus README/PROGRESS/src
    #[arg(long)]
    pub facts: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum GoalCommands {
    Create {
        #[arg(long)]
        objective: String,
        #[arg(long = "acceptance", required = true)]
        acceptance: Vec<String>,
        #[arg(long = "scope")]
        scope: Vec<String>,
    },
    Get {
        #[arg(long)]
        json: bool,
    },
    Complete {
        #[arg(long = "evidence", required = true)]
        evidence: Vec<String>,
        #[arg(long)]
        reviewer: String,
        #[arg(long)]
        verdict: String,
    },
    Abandon {
        #[arg(long)]
        reason: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum PlanCommands {
    Create {
        #[arg(long)]
        title: String,
        #[arg(long = "item", required = true)]
        item: Vec<String>,
    },
    Get {
        #[arg(long)]
        json: bool,
    },
    Done {
        #[arg(long)]
        id: u32,
    },
}

#[derive(Args, Debug, Clone)]
pub struct AutoresearchArgs {
    /// Brain-Backend (z.B. chatgpt, claude, deepseek)
    #[arg(long)]
    pub brain: String,

    /// Messbares Ziel in Textform (fließt in den Modify-Prompt ein)
    #[arg(long)]
    pub goal: String,

    /// Eval-Befehl — Vertrag: exit 0 + letzte stdout-Zeile ist eine Zahl
    #[arg(long)]
    pub eval: String,

    /// Richtung der Verbesserung: higher|lower
    #[arg(long, default_value = "higher")]
    pub direction: String,

    /// Maximale Anzahl Iterationen
    #[arg(long, default_value = "10")]
    pub max_iterations: usize,

    /// Abbruch nach N Iterationen ohne Verbesserung in Folge
    #[arg(long, default_value = "3")]
    pub no_improve_abort: usize,

    /// Headless-Browser (Standard: sichtbar)
    #[arg(long)]
    pub headless: bool,

    /// Git-Repo-Root (Default: Repo-Root des aktuellen Verzeichnisses)
    #[arg(long)]
    pub workdir: Option<String>,

    /// Timeout des Eval-Befehls in Sekunden
    #[arg(long, default_value = "300")]
    pub eval_timeout: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnose_flags_parsen() {
        let cli = Cli::try_parse_from([
            "webagent",
            "diagnose",
            "--brain",
            "mistral",
            "--headless",
            "--timeout-secs",
            "30",
            "--send-probe",
        ])
        .expect("diagnose sollte parsen");
        match cli.command.expect("Subcommand") {
            Commands::Diagnose(args) => {
                assert_eq!(args.brain, "mistral");
                assert!(args.headless);
                assert_eq!(args.timeout_secs, 30.0);
                assert!(args.send_probe);
                assert_eq!(args.probe_prompt, "Antworte genau mit: DIAGNOSE_OK");
            }
            _other => panic!("falsches Subcommand"),
        }
    }

    #[test]
    fn chat_flags_parsen() {
        let cli = Cli::try_parse_from([
            "webagent",
            "chat",
            "--brain",
            "claude",
            "--headless",
            "--dry-run",
        ])
        .expect("chat");
        match cli.command.expect("Subcommand") {
            Commands::Chat {
                brain,
                headless,
                dry_run,
            } => {
                assert_eq!(brain, "claude");
                assert!(headless);
                assert!(dry_run);
            }
            _other => panic!("falsches Subcommand"),
        }
    }

    #[test]
    fn selftest_flags_parsen() {
        let cli =
            Cli::try_parse_from(["webagent", "selftest", "--live", "--json"]).expect("selftest");
        match cli.command.expect("Subcommand") {
            Commands::Selftest(args) => {
                assert!(args.live);
                assert!(args.json);
            }
            _other => panic!("falsches Subcommand"),
        }
    }

    #[test]
    fn show_hide_nutzen_default_port() {
        let show = Cli::try_parse_from(["webagent", "show", "--brain", "chatgpt"]).expect("show");
        match show.command.expect("Subcommand") {
            Commands::Show(args) => assert_eq!(args.port, webagent::web_ui::DEFAULT_PORT),
            _other => panic!("show erwartet"),
        }
        let hide = Cli::try_parse_from(["webagent", "hide", "--brain", "chatgpt"]).expect("hide");
        match hide.command.expect("Subcommand") {
            Commands::Hide(args) => assert_eq!(args.port, webagent::web_ui::DEFAULT_PORT),
            _other => panic!("hide erwartet"),
        }
    }

    #[test]
    fn check_brain_dev_gruppen_aliasen_root() {
        let via_root = Cli::try_parse_from(["webagent", "doctor", "--brain", "claude", "--json"])
            .expect("doctor");
        let via_check =
            Cli::try_parse_from(["webagent", "check", "doctor", "--brain", "claude", "--json"])
                .expect("check doctor");
        let root_args = match via_root.command.expect("cmd") {
            Commands::Doctor(args) => args,
            _other => panic!("doctor root"),
        };
        let check_args = match via_check.command.expect("cmd") {
            Commands::Check {
                command: CheckCommands::Doctor(args),
            } => args,
            _other => panic!("check doctor"),
        };
        assert_eq!(root_args.brain, check_args.brain);
        assert_eq!(root_args.json, check_args.json);

        let login_root =
            Cli::try_parse_from(["webagent", "login", "--brain", "kimi"]).expect("login");
        let login_brain = Cli::try_parse_from(["webagent", "brain", "login", "--brain", "kimi"])
            .expect("brain login");
        match (login_root.command, login_brain.command) {
            (Some(Commands::Login(a)), Some(Commands::Brain { command })) => match command {
                BrainCommands::Login(b) => {
                    assert_eq!(a.brain, b.brain);
                    assert_eq!(a.timeout, b.timeout);
                }
                _other => panic!("brain login"),
            },
            _other => panic!("login alias"),
        }

        let advanced = Cli::try_parse_from([
            "webagent",
            "advanced",
            "autoresearch-self",
            "--suggestions",
            "3",
        ])
        .expect("advanced alias");
        match advanced.command.expect("cmd") {
            Commands::Dev {
                command: DevCommands::AutoresearchSelf(args),
            } => assert_eq!(args.suggestions, 3),
            _other => panic!("dev autoresearch-self"),
        }
    }

    #[test]
    fn api_serve_brain_default_bleibt_chatgpt() {
        let cli = Cli::try_parse_from(["webagent", "api", "serve"]).expect("api serve");
        match cli.command.expect("cmd") {
            Commands::Api {
                command: ApiCommands::Serve(args),
            } => assert_eq!(args.brain, "chatgpt"),
            _other => panic!("api serve"),
        }
    }

    #[test]
    fn serve_alias_entspricht_api_serve() {
        let via_api = Cli::try_parse_from([
            "webagent",
            "api",
            "serve",
            "--brain",
            "auto",
            "--headless",
            "--timeout-secs",
            "180",
        ])
        .expect("api serve");
        let via_alias = Cli::try_parse_from([
            "webagent",
            "serve",
            "--brain",
            "auto",
            "--headless",
            "--timeout-secs",
            "180",
        ])
        .expect("serve");
        let api_args = match via_api.command.expect("Subcommand") {
            Commands::Api {
                command: ApiCommands::Serve(args),
            } => args,
            _other => panic!("api serve erwartet"),
        };
        let alias_args = match via_alias.command.expect("Subcommand") {
            Commands::Serve(args) => args,
            _other => panic!("serve erwartet"),
        };
        assert_eq!(api_args.brain, "auto");
        assert_eq!(alias_args.brain, "auto");
        assert!(api_args.headless && alias_args.headless);
        assert_eq!(api_args.timeout_secs, Some(180.0));
        assert_eq!(alias_args.timeout_secs, Some(180.0));
        assert_eq!(api_args.port, webagent::web_ui::DEFAULT_PORT);
        assert_eq!(alias_args.port, webagent::web_ui::DEFAULT_PORT);
    }

    #[test]
    fn bot2bot_worker_bleibt_aufrufbar() {
        let cli = Cli::try_parse_from([
            "webagent",
            "bot2bot-worker",
            "--brain",
            "deepseek",
            "--once",
        ])
        .expect("bot2bot-worker trotz hide");
        match cli.command.expect("Subcommand") {
            Commands::Bot2BotWorker { brain, once, .. } => {
                assert_eq!(brain, "deepseek");
                assert!(once);
            }
            _other => panic!("bot2bot-worker erwartet"),
        }
    }
}
