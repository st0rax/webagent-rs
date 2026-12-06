//! WebAgent — lokaler, browserbasierter Agent (Rust-Port des Python-Originals).
//!
//! Plattformunabhängiger Kern: Windows, Linux, Android (Browser via Embedded WebView).
//! Prozess-Liveness liefert dieses Crate selbst (siehe [`ProcessSnapshot`]), damit der
//! Kern überall baut. Zeitstempel werden *formatiert* über [`civil_utc`] (Python-kompatibel,
//! siehe dort) und *geparst* über `time` — das ist ohnehin Dependency.

// Modul-Übersicht, gruppiert nach Schicht (siehe docs/ARCHITECTURE.md).
// Alle Module `pub`: die echte API-Fläche ist kleiner (nur das Binary nutzt
// ~31 Module direkt) — Verschlankung ist als P1 notiert, sie erfordert das
// Löschen toter Items (siehe docs/ARCHITECTURE.md → "API-Fläche").

// ── core: plattformreiner Kern (keine UI/Browser-Abhängigkeiten) ──
// T-1013: api_bridge, browser_inference, comms, free_cloud_chat, https_client,
// oobe, session and source_scope now live in webagent-api; `relay` moved with
// them and is re-exported below. Existing `crate::<module>` paths stay valid.
// T-1051: web_ui / web_ui_api (+ group_run / fakebrain) live in webagent-webui
// and are re-exported below.
// T-1052: TUI/REPL/chat_tui/bin_hooks/brain_grid/wall/welcome/canary/autoresearch
// live in webagent-tui and are re-exported below.
pub mod startup;

// ── agent: Steuerung & Agent-Schleife ──
// T-1049: controller (+ memory) live in webagent-controller (re-exported below).
// `counting` calls WebBackendFactory::create_brain_backend; that BackendFactory
// impl lives in webagent-transport/browser/backend.rs, so the module stays here
// until the factory is injected as a trait object (separate task).
pub mod counting;

// ── bench: Messung & Selbst-Verbesserung ──
// T-1048: benchmark cluster lives in webagent-benchmark (re-exported below).
// Controller-Adapter bleibt am Root (kein benchmark→controller Cycle).
pub mod bench_phase_b;
pub use bench_phase_b::run_benchmark;
pub mod brains_health;

// ── workers: Parallelität & Gesundheit ──
pub mod bot2bot_worker;

// T-1011/T-1012/T-1013/T-1051/T-1052: library crates re-exported so the root
// keeps its public API and `crate::<module>` / `webagent::<module>` paths.
pub use webagent_api::*;
pub use webagent_benchmark::*;
pub use webagent_controller::*;
pub use webagent_core::*;
pub use webagent_transport::*;
pub use webagent_tui::*;
pub use webagent_webui::*;

/// Kompatibilitaets-Aliasse (T-1047 unter `benchmark/`, T-1048 im Member-Crate).
pub use benchmark::bench_harvest;
pub use benchmark::bench_scoring;
