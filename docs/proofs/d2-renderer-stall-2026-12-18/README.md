**Referenz.** Beleg der D-2-Welle `fix/d2-renderer-stall`; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# D-2 — Renderer-Stall: Liveness-Gate vor jeder harten Navigation (2026-12-18)

Behebung des D-2-Blockers aus dem Dogfooding-Versuch 6: der WebView2-Renderer
kann einfrieren. Die harte Navigation lief dann in das volle Navigationsbudget
(30 s) und **beendete den Turn** — mit einem Timeout, dessen Ursache nur
vermutet wurde („WebView moeglicherweise eingefroren“).

## Bindung

- Branch: `fix/d2-renderer-stall`
- Basis: `origin/master` = `0e378bbbfca89ff431b09821b92f9387a7d5246e`
  (Merge von PR #239, Ende der B2-Welle)
- Implementierungs-Commit: `0df4361912e600e8bab1026149f4645b893ed348`
- Version: **0.12.33**
- Wave: eigene Ship-Welle (Transport/Relay), **eigener** Review, **eigener**
  PR/Tag/Release/Deploy. Nicht Teil der B2-Welle.

## Anlass (gemessen)

Spielewiese-SSE-Probe vom 2026-12-17 gegen die Bridge von `v0.12.30`,
5 Läufe → 4 ok, 1 Fehler (Runde 2):

```text
auto_attach_timeout: routed=chatgpt after 33s
(Navigation timeout after 32.01s to https://chatgpt.com/ (limit 30s):
 page-timeout: Page-Befehl timeout (WebView moeglicherweise eingefroren))
```

Belege: `sse-probe/sse-fail-run2-070050.txt`, `sse-probe/sse-flake-summary.json`
in `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\`.

Der Fehlertext stammt aus `crates/webagent-transport/src/browser/backend.rs`
(`WebBrainBackend::start()`), **nicht** aus `new_chat` und **nicht** aus dem
Pool-Pfad. Die Fehlerstelle ist damit der **Attach/Start** des Brains.

## Ursachenlage: was gemessen ist und was nicht

**Gemessen / belegt:**

- Die harte Navigation verbrauchte das volle Navigationsbudget (32.01 s bei
  einem Limit von 30 s) und endete mit dem Turn.
- Die Reihenfolge im Code war falsch: `reveal_for_turn()` (das Gegenmittel
  gegen den Freeze geparkter Kacheln) lief **erst nach** `relay_start()`,
  also **nach** der Navigation. Vor der Navigation war das Fenster nicht
  sichtbar und der Renderer nicht aufgeweckt.
- Runtime und View wurden **nach** der Navigation registriert — ein Stall war
  im Start-Pfad also gar nicht „aufzuräumen“ (der Stall-Pfad braucht beide,
  um das Fenster onscreen holen zu können).
- Der Pool-Pfad hatte bereits „Ping (3 s) → recycle_tab“; der Nicht-Pool-
  Start und der Fresh-Tab-Pfad hatten **keinen** Vorcheck.

**Nicht gemessen / weiterhin offen:**

- Es gibt **keinen A/B-Beleg**, dass der Renderer in den Fehlerläufen bereits
  **vor** der Navigation eingefroren war. Die Sichtbarkeitshypothese ist
  damit nicht bewiesen — nur die Korrelation mit den NOACTIVATE-Kacheln.
  Der neue Trace (`WEBAGENT_GENERATION_TRACE=1`) liefert künftig den Beleg.
- Warum der Renderer einfriert, ist offen (Chromium-Compositor, WebView2-
  Runtime, Profilzustand). Diese Welle behandelt die **Folge** (Timeout ohne
  genannte Ursache), nicht die Ursache.

## Entscheidung

**Ein Renderer, der auf einen kurzen Liveness-Ping nicht antwortet, wird nicht
navigiert.** Die Navigation würde das volle Budget verbrauchen und der Turn
wäre verloren. Stattdessen:

1. **Nudge** (Pointer-Pfad, drei Punkte) — das bekannte Gegenmittel gegen den
   Freeze geparkter/NOACTIVATE-Kacheln.
2. **Probe** (kurzer Liveness-Ping).
3. Noch nicht lebendig: **zweiter Nudge** (andere Koordinaten — Chromium
   coalesct gleiche `mouseMoved`-Punkte) + **zweiter Probe**.
4. Weiterhin nicht lebendig: Fehler mit dem Marker `renderer_unresponsive`,
   der ausdrücklich sagt, dass **keine Navigation ausgeführt** wurde.

Das Gate ist die **Entscheidung**, nicht eine Hilfsfunktion: der Aufrufer
navigiert nur bei `Ok(())`.

### Stufen und Zeitbudget

| Stufe | Wake | Probe | Budget (Default) |
|---|---|---|---|
| Gate vor der Navigation | Nudge + Nudge | Ping + Ping | 2 × 3 s |
| Schnellcheck nach dem Onscreen-Holen | Nudge | Ping | 1 × 3 s |

Der Probe-Budget ist `webview_probe_timeout()` (Default 3 s,
`WEBAGENT_WEBVIEW_PROBE_TIMEOUT_MS`, fail-closed gegen `0`/ungültig) — der
gleiche Wert, den der Pool-Pfad seit jeher für seinen 3-s-Ping nutzt. Der
gesamte Stall-Pfad im `start()` liegt damit bei rund 10.5 s statt 32 s.

### Recovery-Kette

```text
Nudge → Probe → Nudge → Probe → Fenster onscreen → Nudge → Probe
      → Fehler `renderer_unresponsive` → genau EIN Relay-Retry
      → relay_stop() + relay_start() (frische Runtime)
```

Der Retry liegt im Relay-Pfad (`webagent-api`), **nicht** im Transport: nur
der Relay kennt den Turn-Kontext. Er greift **ausschließlich** bei Fehlern
mit dem Stall-Marker — ein Login-Fehler, eine Cloudflare-Wand oder ein
normaler Timeout werden **nicht** wiederholt (kein Marker → kein Retry).
Der zweite Versuch ist der letzte: es gibt keine Schleife.

## Was sich im Code geändert hat

### `webagent-core`

- `brain.rs`: `RENDERER_STALL_MARKER` (`renderer_unresponsive`) und
  `is_renderer_stall()` — der Marker ist die einzige Brücke zwischen dem
  Transport-Fehlertext und dem Relay-Pfad.
- `config/brains.rs`: `generation_trace_enabled()` — der Diagnose-Trace ist
  **opt-in** (`WEBAGENT_GENERATION_TRACE=1`; `0/false/no/off` = aus).
- `timeouts.rs`: `webview_probe_timeout()` (Default 3 s, env-überschreibbar,
  fail-closed). Der Test prüft zusätzlich, dass das Probe-Budget **kleiner**
  als das Navigationsbudget ist.

### `webagent-transport`

- **Neu** `browser/stall_guard.rs`: das Gate selbst (`nudge_renderer`,
  `probe_renderer`, `guard_navigation`), der einzige Ort für den Nudge-Pfad
  (vorher lag er in `surface.rs`).
- `page_driver.rs`: neue Trait-Methode `probe_liveness(budget)`. Der Standard
  wertet `1+1` aus; der WebView2-Treiber überschreibt sie mit seinem
  **kurzen** Kanal-Timeout (`ping`), damit der Ping in Sekunden endet und
  nicht im Eval-Budget (35 s) hängt.
- `browser/backend.rs`:
  - `start()`: Runtime und View werden **vor** der Navigation registriert;
    dann Gate → Fenster onscreen → Schnellcheck; bei endgültigem Stall
    `stop()` + Fail-fast mit benannter Ursache.
  - `new_chat()`: Gate vor der harten Navigation (Fallback nach dem
    New-Chat-Klick).
- `browser_pool.rs`: Gate vor der Navigation im Fresh-Tab-Pfad; der Stall
  schließt den Tab und nutzt dieselbe Nuke-Logik wie ein Navigate-Timeout.
- `browser/surface.rs`: `wake_renderer()` delegiert an `stall_guard`
  (eine Nudge-Quelle), neu `ensure_renderer_ready_for_navigation()`.

### `webagent-api`

- `relay.rs`: `start_backend_with_stall_retry()` — genau ein Retry mit frischer
  Runtime, nur bei `is_renderer_stall()`.

## Regressionstests (Entscheidungen, keine Helfer-Tests)

| Test | Aussage |
|---|---|
| `browser::stall_guard::tests::lebender_renderer_passiert_das_gate_und_navigiert` | lebender Renderer → Gate passiert → die Navigation **läuft wirklich** (URL belegt) |
| `browser::stall_guard::tests::eingefrorener_renderer_blockiert_die_navigation_mit_ursache` | eingefrorener Renderer → **keine** Navigation, Fehler nennt Ursache + „keine Navigation ausgeführt“ |
| `browser::stall_guard::tests::schnellcheck_nutzt_nur_eine_stufe` | der Schnellcheck kostet **eine** Stufe (Budget-Bound) |
| `browser::stall_guard::tests::gate_prueft_die_antwort_und_nicht_die_absicht` | geprüft wird die **Antwort**, nicht die Absicht |
| `browser::backend::stall_guard_tests::new_chat_navigiert_wenn_der_renderer_lebt` | `new_chat` navigiert bei lebendem Renderer |
| `browser::backend::stall_guard_tests::new_chat_navigiert_nicht_in_einen_eingefrorenen_renderer` | `new_chat` navigiert **nicht** in einen eingefrorenen Renderer |
| `relay::tests::d2_renderer_stall_beim_attach_wird_einmal_wiederholt` | Stall → **genau ein** Retry, vorher ein `relay_stop` |
| `relay::tests::d2_attach_fehler_ohne_stall_marker_wird_nicht_wiederholt` | Login-Fehler → **kein** Retry, **kein** Stop |
| `relay::tests::d2_dauerhafter_stall_wird_nicht_endlos_wiederholt` | zweiter Stall → Fehler, **maximal zwei** Starts |
| `timeouts::tests::d2_probe_timeout_ist_kurz_und_fail_closed` | 3 s Default, env-überschreibbar, fail-closed, kleiner als das Navigationsbudget |
| `brain::tests::renderer_stall_marker_erkennt_nur_den_stall` | der Marker erkennt **nur** den Stall (kein Login, kein Navigationstimeout) |
| `config::brains::tests::generation_trace_ist_opt_in` | der Trace ist opt-in |

## Betrieb (Watchdog)

Der Repo-Teil behandelt die Folge im Prozess. Ein **eingefrorener
WebView2-Prozess** lässt sich nicht in-process heilen — das bleibt Betrieb.
Der Watchdog der Spielewiese bekommt dafür die Stall-Erkennung:

- `watchdog.ps1 -CheckStall -StallMinutes N` (die Schalter existierten bereits,
  sie waren nur nicht aktiviert).
- Die geplante Aufgabe **„WebAgent Bridge Watchdog“** ruft den Watchdog jetzt
  mit `-CheckStall -StallMinutes 30` auf. Vorher: nur `-Once`.
- Entscheidungsregel: `Cleanup ⇔ (Alter des letzten Bench-Events ≥ Schwelle)
  ∧ (mindestens ein WebAgent-WebView-Prozess)`. Ein fremdes WebView (z. B.
  TeamViewer) wird nicht angefasst — der Filter greift nur auf
  `*webagent\profiles*` bzw. `*webview-exe-name=webagent.exe*`.
- Belege: `d2-ops-watchdog-task.json` (Aufgabe **vorher**),
  `d2-ops-watchdog-task-after.json` (Aufgabe **nachher**),
  `d2-ops-stall-probe.json` (read-only Entscheidungsprobe),
  `d2-ops-watchdog-run.log` (ein echter `-Once`-Lauf: Bridge OK, PID
  unverändert).

## Gates

Fail-closed Gate-Runner `d2_gate_runner.py` (abgeleitet aus
`b2_gate_runner.py`): pro Gate argv, cwd, HEAD und Porcelain-Status vor und
nach dem Lauf, Exit-Code, Logpfad, Log-SHA-256 und die *semantischen*
Testzahlen. Ein Gate mit **null** gelaufenen Tests gilt als **fehlgeschlagen**.

Wichtig: die Transport-Suite läuft mit **aktiviertem `webview`-Feature**.
Ohne dieses Feature kompiliert der `start()`-Pfad (Runtime-Registrierung +
Gate) gar nicht — ein grüner Lauf wäre ein False-Green.

| Gate | Inhalt |
|---|---|
| `loader_repair` | WebView2Loader.dll in den gemeinsamen Target-Ordner |
| `cargo_fmt_check` | `cargo fmt --all -- --check` |
| `transport_tests` | komplette Transport-Suite **mit** `webview`-Feature |
| `focused_d2_transport_tests` | die sechs neuen Transport-Entscheidungstests |
| `api_tests` | komplette API-Suite |
| `focused_d2_api_tests` | die drei neuen Relay-Tests |
| `core_d2_tests` | die drei neuen Core-Tests |
| `core_brain_tests` | `brain::tests` |
| `core_config_brains_tests` | `config::brains::tests` |
| `core_clippy` / `transport_clippy` / `api_clippy` / `root_clippy` | `-D warnings` |
| `root_tests` / `root_bin_tests` | Lib- und Bin-Target des Root-Crates |
| `webui_tests` | Web-UI-Suite |
| `workspace_check` / `transport_webview_check` | Build mit und ohne `webview` |
| `committed_diff_check` | `git diff --check <base>..HEAD` |

### Vorbestehende Fehler (nicht von dieser Welle verursacht)

Die komplette Core-Suite zeigt am Basis-Commit `0e378bbb` **739 passed / 2
failed** und am Branch **740 passed / 2 failed** (die Welle fügt drei Tests
hinzu). Die zwei Fehler sind **identisch** und **vorbestehend**:

- `taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariant)
- `timeouts::tests::test_env_multiplier`

Beide schlagen **seriell** (`--test-threads=1`) am Basis-Commit genauso fehl
(Beleg: `d2-core-baseline-0e378bbb.log`, SHA-256 siehe Gate-Summary). Das
GateSet dieser Welle fährt deshalb — wie in den vorherigen Wellen — die
**betroffenen** Core-Teilmengen, nicht die komplette Core-Suite.

## Grenzen — was diese Welle NICHT behauptet

- **Kein A/B-Beleg** zur Sichtbarkeitshypothese (siehe oben).
- **Keine in-process-Heilung** eines eingefrorenen WebView2-*Prozesses*.
- **F-2** (Prompt-Budget) und die **unbekannte ursprüngliche Panic-Ursache**
  bleiben unberührt und offen.
- Der **Klick-Pfad** in `new_chat` (New-Chat-Button) ist bewusst **nicht**
  mit einem Gate versehen: er ist keine harte Navigation, und ein Gate vor
  dem Klick würde einen legitimen, aber busy Renderer als „tot“ einstufen.
  Der Klick-Pfad hängt im Fehlerfall am Eval-Budget (35 s) — ein **eigenes**,
  hier nicht behobenes Budget.
- Der Turn wird durch das Gate **nicht** gerettet, wenn der Provider selbst
  haengt: das Gate erkennt nur einen toten Renderer.
- **Kein** weiterer Attempt-6-Lauf: das Kontingent „genau ein Continuation“
  ist verbraucht. Nach dieser Welle braucht es einen **neuen** Controller
  (neuer `ATTEMPT_DIR`, neuer Base-Head/Plan/Manifest), ein neues unabhängiges
  Controller-Review und eine **neue ausdrückliche** Freigabe des Eigentümers.

## Dateien (Implementierungs-Commit)

```
Cargo.lock
Cargo.toml
crates/webagent-api/src/relay.rs
crates/webagent-core/src/brain.rs
crates/webagent-core/src/config/brains.rs
crates/webagent-core/src/config/mod.rs
crates/webagent-core/src/timeouts.rs
crates/webagent-transport/src/browser/backend.rs
crates/webagent-transport/src/browser/mod.rs
crates/webagent-transport/src/browser/stall_guard.rs   (neu)
crates/webagent-transport/src/browser/surface.rs
crates/webagent-transport/src/browser/verify/tests.rs
crates/webagent-transport/src/browser_pool.rs
crates/webagent-transport/src/mock_page.rs
crates/webagent-transport/src/page_driver.rs
crates/webagent-transport/src/webview_runtime/driver.rs
```
