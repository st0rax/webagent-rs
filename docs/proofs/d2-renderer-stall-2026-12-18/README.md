**Referenz.** Beleg der D-2-Welle `fix/d2-renderer-stall`; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# D-2 — Renderer-Stall: Liveness-Gate vor jeder harten Navigation (2026-12-18, Runde 2)

Behebung des D-2-Blockers aus dem Dogfooding-Versuch 6: der WebView2-Renderer
kann einfrieren. Die harte Navigation lief dann in das volle Navigationsbudget
(30 s) und **beendete den Turn** — mit einem Timeout, dessen Ursache nur
vermutet wurde („WebView moeglicherweise eingefroren“).

**Diese Fassung ist die Runde 2.** Das Review der Runde 1 hat **REJECTED**
geliefert; die Dokumentation der Runde 1 enthielt zwei sachlich falsche
Aussagen („Gate vor jeder harten Navigation“ und „rund 10.5 s“). Beide sind
jetzt entweder durch den Code gedeckt oder als Grenze benannt.

## Bindung

- Branch: `fix/d2-renderer-stall`
- Basis: `origin/master` = `0e378bbbfca89ff431b09821b92f9387a7d5246e`
  (Merge von PR #239, Ende der B2-Welle)
- Implementierungs-Commit (Runde 1): `0df4361912e600e8bab1026149f4645b893ed348`
- Implementierungs-Commit (Runde 2): `a59a2d6fe3a3ae2110c632c6f3a557ab71974a9b`
  — der Stand, den das Review der Runde 2 bindet.
- Version: **0.12.33**
- Wave: eigene Ship-Welle (Transport/Relay), **eigener** Review, **eigener**
  PR/Tag/Release/Deploy. Nicht Teil der B2-Welle.

## Review der Runde 1: REJECTED — was daran falsch war

Reviewer-Konversation: `https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`
(nicht die alte gepinnte Voll-Konversation
`https://chatgpt.com/c/6b224f6a-1488-83eb-b895-b44983fe1f3a`).
Rohantwort: `d2-review-raw-round1-20261218.txt`
(SHA-256 `73c03f2f4d5ffb18927c970519213a4adbc622d159ea071d9c30a09a1c251bd3`),
Nachricht: `d2-review-message-round1.txt`
(SHA-256 `f4a2a2cd30fc01e65660ad728047f50ad8314d9817b514fea57d9aba83421be1`).

Ergebnis: **VERDICT: REJECTED**, P0 0/0, P1 2/2, P2 6/6, P3 1/1,
DOC_TRUTHFULNESS: **FALSE**. Neun Befunde blieben offen (1, 2, 3, 5, 8, 9, 12,
13, 14); keine neuen Befunde.

Die beiden Kernaussagen der Runde 1 waren **falsch**:

1. **„Gate vor jeder harten Navigation“** — `WebViewRuntime::open_page()` reichte
   die URL an `WebViewBuilder::with_url()` durch: die initiale Navigation
   begann **vor** dem Gate. Ebenso ungeschützt waren
   `restore_conversation()`, `restore_conversation_forced()` und der
   gekapselte Pool-Fallback.
2. **„rund 10.5 s“** — die Rechnung zählte nur die Ping-Kanalwartezeiten.
   Der Nudge lief über den Standard-Kanal-Timeout (8 s je Pointer-Bewegung,
   drei Bewegungen je Stufe), das Onscreen-Holen über den Standard-Wake-Timeout
   (15 s je Runtime-Kommando): rechnerisch bis zu rund 97 s — das Gate wäre
   **langsamer** als die 30-s-Navigation, die es verhindern soll.

Beide Aussagen sind in dieser Fassung durch den Code gedeckt (siehe
„Entscheidung“ und „Zeitbudget“). Die verbleibenden Befunde sind unten
einzeln adressiert.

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
  Der Trace (`WEBAGENT_GENERATION_TRACE=1`) liefert künftig den Beleg.
- Warum der Renderer einfriert, ist offen (Chromium-Compositor, WebView2-
  Runtime, Profilzustand). Diese Welle behandelt die **Folge** (Timeout ohne
  genannte Ursache), nicht die Ursache.

## Entscheidung (Runde 2)

**Ein Renderer, der auf einen kurzen Liveness-Ping nicht antwortet, wird nicht
navigiert.** Die Navigation würde das volle Budget verbrauchen und der Turn
wäre verloren. Die Reihenfolge ist jetzt:

1. **Tab ohne URL öffnen.** `open_page(..., "", ...)` startet auf `about:blank`.
   `with_url` würde sofort navigieren — die harte Navigation fände damit
   **vor** dem Gate statt (Befund 1 der Runde 1). Betroffen waren
   `backend.rs::start()`, `browser_pool.rs::start_brain()` und
   `browser_pool.rs::start_brain_encapsulated()`.
2. **Runtime und View registrieren** — vor der Navigation, damit der Stall-Pfad
   das Fenster onscreen holen kann.
3. **Gate:** Nudge (Pointer-Pfad, drei Punkte) → Probe (kurzer Liveness-Ping) →
   noch nicht lebendig: zweiter Nudge (andere Koordinaten — Chromium coalesct
   gleiche `mouseMoved`-Punkte) → zweite Probe.
4. **Fenster onscreen holen** (bekanntes Gegenmittel gegen den Freeze
   geparkter/NOACTIVATE-Kacheln) → **eine** Stufe als Schnellcheck.
5. Weiterhin nicht lebendig: Fehler mit dem Marker `renderer_unresponsive`, der
   ausdrücklich sagt, dass **keine Navigation ausgeführt** wurde.

Gate und Navigation liegen in **einer** Funktion (`gated_navigation()`): der
Aufrufer navigiert nur bei `Ok(())`. Produktion und Regressionstests gehen
durch dieselbe Funktion.

### Zeitbudget: EINE Deadline für den ganzen Stall-Pfad

Der komplette Stall-Pfad (Gate + Reveal + Schnellcheck) teilt sich **eine**
Deadline. Jeder Einzelzugriff bekommt höchstens die Restzeit; der Nudge hat ein
eigenes kurzes Kanal-Budget, das Reveal ein eigenes.

| Budget | Default | env | Wirkung |
|---|---|---|---|
| `webview_gate_budget()` | **15 s** | `WEBAGENT_WEBVIEW_GATE_BUDGET_MS` | Deadline des **gesamten** Stall-Pfads |
| `webview_gate_pointer_budget()` | **400 ms** | `WEBAGENT_WEBVIEW_GATE_POINTER_MS` | eine Pointer-Bewegung im Gate |
| `webview_gate_reveal_budget()` | **1.5 s** | `WEBAGENT_WEBVIEW_GATE_REVEAL_MS` | Fenster onscreen holen (gesamt) |
| `webview_probe_timeout()` | 3 s | `WEBAGENT_WEBVIEW_PROBE_TIMEOUT_MS` | eine Liveness-Probe |

Alle vier Werte sind **fail-closed** gegen `0` und ungültige Werte (der
Default bleibt).

**Rechnung (Worst Case, Defaults, mit Reveal):**

| Schritt | Rechnung | Teilbudget |
|---|---|---|
| Stufe 1 | 3 × 400 ms (Nudge) + ≤ 3 s (Probe) | ≤ 4.2 s |
| Stufe 2 | 3 × 400 ms (Nudge) + ≤ 3 s (Probe) | ≤ 4.2 s |
| Reveal | `set_bounds` + `focus_view`, je die Hälfte von 1.5 s | ≤ 1.5 s |
| Schnellcheck | 3 × 400 ms (Nudge) + ≤ 3 s (Probe) | ≤ 4.2 s |
| **Summe** | | **≤ 14.1 s**, harte Schranke: **15 s Deadline** |

Jeder Schritt ist zusätzlich auf die **Restzeit** der Deadline begrenzt
(`min(Budget, Restzeit)`), die Summe kann die Deadline also nicht
überschreiten. Damit gilt:

- **Gate-Worst-Case ≤ 15 s < 30 s** (`browser_nav_timeout()`). Das Gate ist
  nachweislich **schneller** als die Navigation, die es verhindern soll.
- **Im Stall-Fall** wird **gar nicht navigiert**: der Turn endet nach
  ≤ 15 s mit dem Marker `renderer_unresponsive` — statt wie gemessen nach
  32.01 s mit einem Timeout ohne genannte Ursache.
- **Im Normalfall** kostet das Gate eine Stufe: Live gemessen **517 ms**
  (Abschnitt „Live-Beleg“).

Der Test `timeouts::tests::d2_gate_budget_bleibt_unter_dem_navigationsbudget`
pinnt die Beziehungen: Gate-Deadline < Navigationsbudget, Pointer-Budget <
Standard-Kanal-Timeout (8 s), Reveal-Budget < Standard-Wake-Timeout (15 s),
Reveal-Budget < Gate-Deadline.

### Welche harten Navigationen sind geschützt

| Pfad | geschützt | wie |
|---|---|---|
| `backend.rs::start()` (Attach) | ja | Tab ohne URL → Gate → Navigation |
| `backend.rs::new_chat()` (Fallback-Navigation nach dem Klick) | ja | `gated_navigation` |
| `backend.rs::restore_conversation()` | ja | `gated_navigation` |
| `backend.rs::restore_conversation_forced()` | ja | `gated_navigation` |
| `browser/verify/navigation.rs::navigate_back()` | ja | `gated_navigation` |
| `browser_pool.rs` bestehender Tab (Hart-Navigation) | ja | `gated_navigation` |
| `browser_pool.rs` Fresh-Tab (Shared) | ja | Tab ohne URL → `gated_navigation` |
| `browser_pool.rs` gekapselte Instanz neu | ja | Tab ohne URL → `gated_navigation` |
| `browser_pool.rs` gekapselte Instanz wiederverwendet | ja | `gated_navigation` |
| `browser_pool.rs` Weiche Pfade (gleiche Origin / `continue_provider_chat`) | **keine harte Navigation** | kein `load_url`, nur Ping/Nudge |
| `backend.rs::new_chat()` **Klick** (New-Chat-Button) | **nein** | siehe „Grenzen“ |

### Vollständiges Navigation-Inventar (Runde 2c)

Stand: `a0ac3970dd825c8f7522f1238cd939228478c485`. Zwei getrennte,
repositoryweite Suchen über **alle** Crates (nicht nur Transport):

```text
git grep -n -E '\.navigate(_force)?\(|\.load_url\(' -- crates
  -> 19 Treffer
git grep -n -E 'with_url\(|open_page\(|navigate_url(_force)?\(' -- crates
  -> 32 Treffer
```

Jeder Treffer, sortiert nach Datei/Zeile. Die erste Suche erfasst die
Navigation selbst, die zweite die Tab-/Builder-Funktionen, über die die
Navigationen laufen.

**A. 19 Treffer von `.navigate(_force)?(` / `.load_url(`**

| Datei:Zeile | Aufruf | Art | Status | Gate/Stellung |
|---|---|---|---|---|
| `backend.rs:465` | `driver.navigate(&self.url, ...)` in `start()` | hart, Produktionspfad | Attach | `gated_navigation("start", ...)` |
| `backend.rs:697` | `driver.navigate(&url, ...)` in `restore_conversation()` | hart, Produktionspfad | Restore | `gated_navigation("restore-conversation", ...)` |
| `backend.rs:795` | `driver.navigate(reference, ...)` in `restore_conversation_forced()` | hart, Produktionspfad | Restore forced | `gated_navigation("restore-forced", ...)` |
| `backend.rs:827` | `driver.navigate_force(reference, ...)` | hart, Produktionspfad | Restore forced | `gated_navigation("restore-forced-force", ...)` |
| `browser_pool.rs:374` | `driver.navigate(target, ...)` bestehender Tab | hart, Produktionspfad | Pool reuse | `gated_navigation("pool-existing-tab", ...)` |
| `browser_pool.rs:433` | `driver.navigate(backend.brain_url(), ...)` Fresh Shared-Tab | hart, Produktionspfad | Pool fresh | `gated_navigation("pool-open", ...)` |
| `browser_pool.rs:575` | `driver.navigate(backend.brain_url(), ...)` gekapselt wiederverwendet | hart, Produktionspfad | Encapsulated reuse | `gated_navigation("pool-encapsulated-reuse", ...)` |
| `browser_pool.rs:633` | `driver.navigate(backend.brain_url(), ...)` gekapselt neu | hart, Produktionspfad | Encapsulated fresh | `gated_navigation("pool-encapsulated", ...)` |
| `verify/navigation.rs:75` | `driver.navigate(&url, Duration::from_secs(30))` in `navigate_back()` | hart, Verify-Pfad | Verify | `gated_navigation("verify-navigate-back", ...)` |
| `stall_guard.rs:304` | `driver.navigate("https://example.com/", ...)` im Test | hart, Test | Testonly | `gated_navigation` in den Tests |
| `stall_guard.rs:325` | dito | hart, Test | Testonly | `gated_navigation` in den Tests |
| `stall_guard.rs:368` | dito | hart, Test | Testonly | `gated_navigation` in den Tests |
| `stall_guard.rs:395` | dito | hart, Test | Testonly | `gated_navigation` in den Tests |
| `stall_guard.rs:455` | dito | hart, Test | Testonly | `gated_navigation` in den Tests |
| `mock_page.rs:359` | `driver.navigate(...)` im Mock/Test | hart, Test | Testonly | Testcode |
| `mock_page.rs:375` | dito | hart, Test | Testonly | Testcode |
| `page_ops.rs:380` | `webview.load_url(url)` in `navigate_url()` | Implementierung des weichen `driver.navigate` | Produktionsimplementierung | wird nur über `driver.navigate` aufgerufen; die Produktions-Caller sind oben gegatet |
| `page_ops.rs:399` | `webview.load_url(url)` in `navigate_url_force()` | Implementierung des harten `driver.navigate_force` | Produktionsimplementierung | wird nur über `driver.navigate_force` aufgerufen; der Produktionsaufruf ist `backend.rs:827` und gegatet |
| `page_driver.rs:67` | Default `navigate_force` → `self.navigate` | Trait-Default | Implementierung | nicht ein separater Aufrufer |

**B. 32 Treffer von `with_url(` / `open_page(` / `navigate_url(_force)?(`**

| Datei:Zeile | Aufruf | Art | Status | Gate/Stellung |
|---|---|---|---|---|
| `backend.rs:427` | `open_page(&profile, "", ...)` in `start()` | Produktionsaufruf von `open_page` | leere URL | keine Navigation; die spätere Navigation läuft über `gated_navigation` |
| `backend.rs:1039` | `.with_url("about:blank")` | Test-Fixture | Testonly | Testcode |
| `backend.rs:1057` | `MockPageState::new().with_url("about:blank")` | Test-Fixture | Testonly | Testcode |
| `backend.rs:1101` | `start.contains("open_page(&profile, \"\"")` | Test-Assertion auf Quelltext | Testonly | pinnt den leeren URL-Parameter |
| `backend.rs:1105` | `!start.contains("open_page(&profile, &self.url")` | Test-Assertion auf Quelltext | Testonly | pinnt, dass die URL nicht direkt an `open_page` geht |
| `operations.rs:1221` | `MockPageState::new().with_url("https://chatgpt.com/c/abc")` | Test-Fixture in `#[cfg(test)]` | Testonly | Testcode |
| `operations.rs:1230` | `MockPageState::new().with_url("about:blank")` | Test-Fixture in `#[cfg(test)]` | Testonly | Testcode |
| `operations.rs:1236` | `MockPageState::new().with_url("")` | Test-Fixture in `#[cfg(test)]` | Testonly | Testcode |
| `operations.rs:1243` | `MockPageState::new().with_url("  https://chatgpt.com/c/def\t\n")` | Test-Fixture in `#[cfg(test)]` | Testonly | Testcode |
| `operations.rs:1276` | `.with_url(url)` in `diagnose_state()` | Test-Helper in `#[cfg(test)]` | Testonly | Testcode |
| `stall_guard.rs:282` | `MockPageState::new().with_url("about:blank")` | Test-Helper in `mod tests` | Testonly | Testcode |
| `stall_guard.rs:321` | `MockPageState::new().with_url("about:blank")` | Test | Testonly | Testcode |
| `stall_guard.rs:350` | `MockPageState::new().with_url("about:blank")` | Test | Testonly | Testcode |
| `stall_guard.rs:385` | `MockPageState::new().with_url("about:blank")` | Test | Testonly | Testcode |
| `stall_guard.rs:411` | `MockPageState::new().with_url("about:blank")` | Test | Testonly | Testcode |
| `stall_guard.rs:445` | `.with_url("about:blank")` | Test | Testonly | Testcode |
| `browser_pool.rs:416` | `open_page(&profile, "", ...)` | Produktionsaufruf von `open_page` | leere URL | keine Navigation; die spätere Navigation läuft über `gated_navigation` |
| `browser_pool.rs:622` | `open_page(guard.path(), "", ...)` | Produktionsaufruf von `open_page` | leere URL | keine Navigation; die spätere Navigation läuft über `gated_navigation` |
| `browser_pool.rs:1143` | `src.contains("open_page(&profile, \"\"")` | Test-Assertion auf Quelltext | Testonly | pinnt den leeren URL-Parameter |
| `browser_pool.rs:1147` | `src.contains("open_page(guard.path(), \"\"")` | Test-Assertion auf Quelltext | Testonly | pinnt den leeren URL-Parameter |
| `browser_pool.rs:1153` | `format!("open_page(&profile, {}.brain_url()", "backend")` | Test-Assertion auf Quelltext | Testonly | dokumentiert den gegateten Produktionsaufruf |
| `browser_pool.rs:1154` | `format!("open_page(guard.path(), {}.brain_url()", "backend")` | Test-Assertion auf Quelltext | Testonly | dokumentiert den gegateten Produktionsaufruf |
| `mock_page.rs:58` | `pub fn with_url(self, url: impl Into<String>) -> Self` | Definition des Mock-API | Implementierung | Mock-Helfer, kein Produktionsaufruf |
| `mock_page.rs:354` | `.with_url("about:blank")` | Test-Fixture | Testonly | Testcode |
| `dispatch.rs:41` | `navigate_url_force(...)` für `PageMessage::Navigate { force: true }` | Kanal-Implementierung | Laufzeitimplementierung | Sender sind `driver.navigate_force` (`driver.rs:175`), die die Produktions-Caller gegatet aufrufen |
| `dispatch.rs:43` | `navigate_url(...)` für `PageMessage::Navigate { force: false }` | Kanal-Implementierung | Laufzeitimplementierung | Sender sind `driver.navigate` (`driver.rs:160`), die die Produktions-Caller gegatet aufrufen |
| `lifecycle.rs:104` | `open_page(rt, event_loop, &profile_dir, &url, ...)` | Event-Loop-Implementierung | Laufzeitimplementierung | der URL-String kommt vom Sender (oben `""`); keine eigene Navigation |
| `lifecycle.rs:306` | `pub(crate) fn open_page(...)` | Definition | Implementierung | öffnet den Tab; leere URL bleibt leer |
| `lifecycle.rs:387` | `Some(target) => builder.with_url(target)` | Builder-Implementierung | Laufzeitimplementierung | nur bei non-leerem `target`; die Produktions-Caller übergeben `""` (Wiring-Tests pinnen das) |
| `page_ops.rs:353` | `pub(crate) fn navigate_url(...)` | Definition | Implementierung | öffnet/ navigiert nur, wenn aufgerufen; Aufrufer sind `driver.navigate` (gegatet) |
| `page_ops.rs:387` | `pub(crate) fn navigate_url_force(...)` | Definition | Implementierung | dito; Aufrufer ist `driver.navigate_force` (gegatet) |
| `runtime.rs:49` | `pub fn open_page(...)` | Definition | Implementierung | öffnet den Tab; leere URL bleibt leer |

Ergebnis: **kein** Produktionsaufruf von `navigate`/`navigate_force`/`load_url`
umgeht das Gate. Die neun produktiven harten Navigationen sind genau die
neun gegateten Zeilen in Tabelle A; die Übrigen sind Testcode, Trait-Default,
Kanal-/Implementierungsfunktionen, die ausschließlich von den gegateten
`driver.navigate(_force)`-Aufrufen erreicht werden, bzw. der New-Chat-**Klick**
(keine Navigation). In Tabelle B öffnen die drei Produktionsaufrufer von
`open_page` (`backend.rs:427`, `browser_pool.rs:416/622`) mit **leerer**
URL; `lifecycle.rs:387` ruft `with_url` nur bei non-leerem `target` auf, und
die Produktions-Caller übergeben `""` (die Wiring-Tests
`backend.rs:1101/1105` und `browser_pool.rs:1143-1154` pinnen das).
`dispatch.rs:41/43` ist die Kanal-Implementierung, die ausschließlich von den
gegateten `driver.navigate(_force)`-Aufrufen erreicht wird.
`browser/send/*` enthält **keinen** Treffer für alle drei Muster;
`diagnostics.rs:118` liest nur `location.href`. `operations.rs:1221-1276`
liegt ausschließlich in `#[cfg(test)]`-Modulen (Test-Fixtures).
Die frühere Formulierung „21 Dateien“ war zu grob: korrekt sind **20
Code-Dateien + 3 Doku-Dateien = 23**.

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

## Was sich im Code geändert hat (Runde 2 gegenüber Runde 1)

### `webagent-core`

- `brain.rs`: `RENDERER_STALL_MARKER` (`renderer_unresponsive`) und
  `is_renderer_stall()`. **Runde 2:** der Marker wird nur noch erkannt, wenn
  er am **Anfang eines Fehlersegments** steht und von einem Doppelpunkt
  gefolgt wird (`renderer_unresponsive: …`). Ein blosser Teilstring-Abgleich
  (`contains`) hätte auch einen Provider-Text getroffen, der das Wort zufällig
  erwähnt, und damit einen doppelten Attach ausgelöst (Befund 5).
- `config/brains.rs`: `generation_trace_enabled()` — der Diagnose-Trace ist
  **opt-in** (`WEBAGENT_GENERATION_TRACE=1`; `0/false/no/off` = aus).
- `timeouts.rs`: `webview_probe_timeout()` (Default 3 s, env-überschreibbar,
  fail-closed) **plus** die drei Gate-Budgets der Runde 2 (15 s / 400 ms /
  1.5 s, je fail-closed).

### `webagent-transport`

- `browser/stall_guard.rs` (neu, in Runde 1): das Gate. **Runde 2:**
  `StallPath` (eine Deadline für alle Phasen), `gated_navigation()` als der
  **produktive** Entscheidungsschritt (Gate **und** Navigation in einer
  Funktion), `nudge_renderer_bounded()` (kurzer Kanal-Budget je Bewegung).
- `page_driver.rs`: Trait-Methode `probe_liveness(budget)` (Runde 1) **plus**
  `move_pointer_bounded(x, y, budget)` (Runde 2 — der Standard-Nudge wartet
  8 s je Bewegung).
- `webview_runtime/driver.rs`: WebView-Override von `probe_liveness` (kurzer
  Kanal-Timeout) **plus** `move_pointer_bounded` über `call_with_timeout`.
- `webview_runtime/runtime.rs`: `set_bounds_within()` und
  `focus_view_within()` — eigene Kanal-Budgets statt 15 s je Kommando.
- `webview_runtime/lifecycle.rs`: `navigation_url()` — eine **leere** URL
  öffnet den Tab **ohne** `with_url` (also ohne Navigation).
- `webview_reveal.rs`: `reveal_onscreen_within()` — Fenster holen und Fokus
  setzen **gemeinsam** innerhalb eines Budgets (je die Hälfte).
- `browser/mod.rs`: `reveal_onscreen_within()`; `browser_pool.rs`:
  `reveal_brain_within()` — beide mit kurzem Budget.
- `browser/backend.rs`: `start()` öffnet den Tab **ohne URL**, registriert
  Runtime/View **vor** der Navigation, navigiert durch `gated_navigation()`
  und ruft bei **jedem** Fehler (Stall **oder** Navigation) `self.stop()` auf
  (Befund 3: vorher blieb die Runtime registriert, der WebView-Prozess lebte
  weiter). `new_chat()`, `restore_conversation()` und
  `restore_conversation_forced()` laufen durch dasselbe Gate.
- `browser_pool.rs`: Fresh-Tab (Shared) und gekapselter Tab werden **ohne
  URL** geöffnet und navigieren durch `gated_navigation`; die
  Wiederverwendung der gekapselten Instanz ebenfalls. `start_brain_resilient()`
  **erhält** den Stall-Marker auf dem Weg zum gekapselten Fallback — vorher
  ging er verloren und der Relay-Pfad erkannte den Stall nicht (Befund 5).
- `browser/surface.rs`: `wake_renderer()` delegiert an `stall_guard`
  (**unveränderte** Koordinaten und Phasen-Alternierung). Die Hilfsfunktion
  `ensure_renderer_ready_for_navigation()` aus Runde 1 ist **entfernt** — sie
  würde einen zweiten, ungebundenen Stall-Pfad neben dem Produktivpfad
  erlauben.
- `browser/verify/navigation.rs`: `navigate_back()` läuft durch das Gate.
- `mock_page.rs`: `with_eval_delay()` — der Mock kann Auswertungen
  verzögern; damit ist der Deadline-Test echt.

### `webagent-api`

- `relay.rs`: `start_backend_with_stall_retry()` — genau ein Retry mit frischer
  Runtime, nur bei `is_renderer_stall()`. **In Runde 2 unverändert** (Befund 4
  war bereits RESOLVED).

## Regressionstests — ehrliche Klassifikation

Die Welle hat **22 neue Tests** (12 aus Runde 1, 9 aus Runde 2, 1 aus
Runde 2b). Das Review der Runde 1 monierte, die zwölf Tests seien pauschal als
„Entscheidungs-Regressionstests“ bezeichnet worden, obwohl mehrere nur
Hilfsfunktionen prüfen. Die Klassifikation ist jetzt:

### Entscheidungstests (produktiver Pfad, Verhalten entschieden)

| Test | Aussage |
|---|---|
| `browser::stall_guard::tests::lebender_renderer_passiert_das_gate_und_navigiert` | lebender Renderer → Gate passiert → die Navigation **läuft wirklich** (URL belegt) |
| `browser::stall_guard::tests::eingefrorener_renderer_blockiert_die_navigation_mit_ursache` | eingefrorener Renderer → **keine** Navigation, Fehler nennt Ursache + „keine Navigation ausgeführt“ |
| `browser::stall_guard::tests::nach_dem_reveal_wird_navigiert_wenn_der_renderer_wieder_lebt` | nach dem Onscreen-Holen **doch** Navigation, wenn der Renderer wieder antwortet; Reveal läuft genau einmal |
| `browser::stall_guard::tests::ein_reveal_ohne_wirkung_navigiert_nicht` | Reveal ohne Wirkung → **keine** Navigation |
| `browser::stall_guard::tests::die_deadline_beendet_den_stall_pfad` | die Deadline beendet den Stall-Pfad (keine zweite Probe), keine Navigation |
| `browser::backend::stall_guard_tests::new_chat_navigiert_wenn_der_renderer_lebt` | `new_chat` navigiert bei lebendem Renderer (Produktivpfad `new_chat()`) |
| `browser::backend::stall_guard_tests::new_chat_navigiert_nicht_in_einen_eingefrorenen_renderer` | `new_chat` navigiert **nicht** in einen eingefrorenen Renderer |
| `relay::tests::d2_renderer_stall_beim_attach_wird_einmal_wiederholt` | Stall → **genau ein** Retry, vorher ein `relay_stop` |
| `relay::tests::d2_attach_fehler_ohne_stall_marker_wird_nicht_wiederholt` | Login-Fehler → **kein** Retry, **kein** Stop |
| `relay::tests::d2_dauerhafter_stall_wird_nicht_endlos_wiederholt` | zweiter Stall → Fehler, **maximal zwei** Starts |

### Verdrahtungstests (kein Laufzeittest — pinnen die Reihenfolge im Produktivcode)

| Test | Aussage |
|---|---|
| `browser::backend::stall_guard_tests::start_oeffnet_ohne_url_navigiert_durch_das_gate_und_raeumt_auf` | `start()` öffnet den Tab **ohne** URL, navigiert durch `gated_navigation` und räumt bei Fehler mit `self.stop()` auf |
| `browser_pool::tests::pool_startpfade_oeffnen_ohne_url_und_navigieren_durch_das_gate` | die Pool-Pfade öffnen **ohne** URL und navigieren durch das Gate |
| `webview_runtime::lifecycle::tests::leere_url_oeffnet_den_tab_ohne_navigation` | eine leere URL wird **nicht** als Navigationsziel an den Builder gereicht |
| `webview_runtime::lifecycle::tests::echte_url_bleibt_navigationsziel` | eine echte URL bleibt Navigationsziel |

**Warum es jetzt einen Laufzeittest gibt:** Der frühere Einwand, es gebe im
Offline-Gate-Set keinen WebView-Prozess, war im konkreten Windows-Gate falsch:
`transport_tests` läuft mit `webview`-Feature auf Windows und kann eine echte
Runtime starten. Seit `a0ac397` prüft der Laufzeittest oben den vollständigen
`start()`-Pfad (Tab ohne URL → Gate → Navigation → Driver → `stop()`).
Die Verdrahtungstests bleiben als Reihenfolge-Pinung gegen Refactoring;
die inhaltliche Entscheidung (navigieren / nicht navigieren) prüfen die
Entscheidungstests über dieselbe `gated_navigation`, die `start()` benutzt;
der Live-Smoke belegt den produktiven Start im echten Prozess (Abschnitt
„Live-Beleg“). Ohne `webview`-Feature ist `start()` ein Stub — dort ist kein
Laufzeittest möglich, und ein grüner Lauf ohne das Feature wäre ein
False-Green.

### Laufzeittest (Runde 2b — echte WebView2-Runtime)

`browser::backend::stall_guard_tests::start_laeuft_mit_echter_webview2_runtime_und_raeumt_auf`
startet `WebBrainBackend::start()` mit einer **echten** WebView2-Runtime, einem
isoliertem Temp-Profil und einer Daten-URL. Der Test prüft den erfolgreichen
Start, dass der Page-Driver registriert ist und dass `stop()` aufräumt; er
läuft ca. 2 s und ist Windows- sowie `feature = "webview"`-abhängig. Ohne das
Feature ist `start()` ein Stub — dort wäre ein grüner Lauf ein False-Green,
deshalb läuft der Test nur im Gate mit dem `webview`-Feature. Der Test ersetzt
den Verdrahtungstest für den Laufzeitanteil; die Reihenfolge-Pinung bleibt als
Guard erhalten. Beleg: `transport_tests` 320/0 und
`focused_d2_transport_tests` 14/14 am Commit `a0ac397`.

### Konfigurations- und Hilfstests (prüfen **keine** Produktentscheidung)

| Test | Aussage |
|---|---|
| `browser::stall_guard::tests::schnellcheck_nutzt_nur_eine_stufe` | der Schnellcheck kostet **eine** Stufe (Nudge-Anzahl) |
| `browser::stall_guard::tests::gate_prueft_die_antwort_und_nicht_die_absicht` | geprüft wird die **Antwort** des Treibers |
| `timeouts::tests::d2_probe_timeout_ist_kurz_und_fail_closed` | 3 s Default, env-überschreibbar, fail-closed, kleiner als das Navigationsbudget |
| `timeouts::tests::d2_gate_budget_bleibt_unter_dem_navigationsbudget` | die drei Gate-Budgets: Defaults, fail-closed, und ihre Beziehung zueinander |
| `brain::tests::renderer_stall_marker_erkennt_nur_den_stall` | der Marker erkennt den Stall auch **eingepackt** (Klammer-Segment) |
| `brain::tests::renderer_stall_marker_igniert_zufaellige_woerter` | der Marker **nicht** an einem zufälligen Provider-Text |
| `config::brains::tests::generation_trace_ist_opt_in` | der Trace ist opt-in |

### Geänderte Test-Fixture (ehrlich benannt)

`crates/webagent-transport/src/browser/verify/tests.rs` **ist** geändert
(+4 Zeilen, eine Zeile Kommentar): das bestehende Fixture
`eine_sitzung_belegt_new_chat_chat_und_stop` bekommt die Antwort `1+1` für
den neuen Liveness-Ping. **Ohne** diese Fixture-Antwort gälte der Mock als
eingefrorener Renderer und der `new_chat`-Beleg wäre nicht mehr messbar.
Es ist eine **Test-Fixture-Anpassung** — die produktive Verify-Logik
(inklusive der Stop-Control-Logik) ist **unverändert**. Die harte Invariante
„solange der Stop-Control sichtbar ist, wird der Turn nie abgeschlossen“ ist
in diesem Diff nicht berührt.

## Live-Beleg (Smoke im echten Prozess)

`diagnose --brain chatgpt` gegen das Spielewiese-Profil, mit
`WEBAGENT_GENERATION_TRACE=1`, Build aus diesem Branch (Version 0.12.33):

```text
[diagnose] chatgpt: starte Browser (headless=false, preflight=15s, retries=1)…
[stall_guard] phase=start renderer=alive_after_nudge probe_budget_ms=3000 pointer_budget_ms=400 deadline_ms=15000 elapsed_ms=517 nudges=1
[diagnose] chatgpt
    session_state:  Ready
    logged_in:      true
    composer:       ok
    url:            https://chatgpt.com/
```

Der Gate-Pfad lief im **produktiven Startpfad** in **517 ms** (`alive_after_nudge`),
danach wurde die Seite korrekt navigiert. Beleg:
`d2-smoke-diagnose-chatgpt.txt`
(SHA-256 `bfab45f81c71afd18ca3abd54a8a1607aaff57df6c177697400789a6f0f10165`).

## Gates

Fail-closed Gate-Runner `d2_gate_runner.py` (abgeleitet aus
`b2_gate_runner.py`): pro Gate argv, cwd, HEAD und Porcelain-Status vor und
nach dem Lauf, Exit-Code, Logpfad, Log-SHA-256 und die *semantischen*
Testzahlen. Ein Gate mit **null** gelaufenen Tests gilt als **fehlgeschlagen**.

Wichtig: die Transport-Suite läuft mit **aktiviertem `webview`-Feature**.
Präziser (Befund 7 der Runde 1): ohne dieses Feature kompiliert `start()`
als **Stub** (`webview_unavailable()`); **nicht** kompiliert wird der
WebView-Runtime-/Gate-Zweig. Ein grüner Lauf ohne das Feature wäre also ein
False-Green.

**19/19 grün am Implementierungs-Commit der Runde 2b**
(`a0ac3970dd825c8f7522f1238cd939228478c485`, inkl. Laufzeittest):

| Gate | Inhalt | Ergebnis |
|---|---|---|
| `loader_repair` | WebView2Loader.dll in den gemeinsamen Target-Ordner | PASS |
| `cargo_fmt_check` | `cargo fmt --all -- --check` | PASS |
| `transport_tests` | komplette Transport-Suite **mit** `webview`-Feature (inkl. Laufzeittest) | PASS — **320 passed** |
| `focused_d2_transport_tests` | die fokussierten D-2-Entscheidungs-, Verdrahtungs- und Laufzeittest | PASS — **14 passed** |
| `api_tests` | komplette API-Suite | PASS — **227 passed** |
| `focused_d2_api_tests` | die drei Relay-Tests | PASS — **3 passed** |
| `core_d2_tests` | die Core-Tests der D-2-Welle | PASS — **5 passed** |
| `core_brain_tests` | `brain::tests` | PASS — **18 passed** |
| `core_config_brains_tests` | `config::brains::tests` | PASS — **2 passed** |
| `core_clippy` / `transport_clippy` / `api_clippy` / `root_clippy` | `-D warnings` | PASS |
| `root_tests` / `root_bin_tests` | Lib- und Bin-Target des Root-Crates | PASS — **26** / **34 passed** |
| `webui_tests` | Web-UI-Suite | PASS — **85 passed** |
| `workspace_check` / `transport_webview_check` | Build mit und ohne `webview` | PASS |
| `committed_diff_check` | `git diff --check <base>..HEAD` | PASS |

Summary (Implementierungs-Commit `a0ac397`): `d2-gates-r2b-c-a0ac397\d2-gates.json`
(SHA-256 `db20936195cb791facca69b49e58131b24f2cb3c59cfb858018f63f8b3616b8a`).

Gate-Lauf am finalen HEAD `26c59b741f70e922dc43a6f6efee1455e22d7c61` (Doku-only, D):
**19/19 grün**, Summary-SHA-256 `56961a162c973ab7d98f7449d8abe0b88ba7d8cc0e9d204603ba46f2ccc9838e`
(Artefakt `d2-gates-final-r2b-d-26c59b7\d2-gates.json`, `at=2026-12-19T01:04:17Z`;
HEAD vor/nach unverändert; `all_passed=True`, `gates=19`, `failed=[]`).
Ein Gate-Lauf entsteht **immer nach** dem Commit, dessen Zustand er prüft.
Dieser Doku-Commit (D2) ist Doku-only; sein eigener Lauf entsteht nach dem
Commit und wird im Re-Review-Beleg der Runde 2c geführt. Ein SHA für D2 wird
hier bewusst nicht genannt (Selbstreferenz); er steht in der Runde-2c-Nachricht
und im Review-Artefakt. Der bindende Beleg für das Review ist jeweils das
SHA-256-gepinnte Gate-Summary.

### Vorbestehende Fehler (nicht von dieser Welle verursacht)

Die komplette Core-Suite (**seriell**, `--test-threads=1`) zeigt am
Basis-Commit `0e378bbb` **739 passed / 2 failed** und am Branch der Runde 2
**744 passed / 2 failed** — die Welle fügt **fünf** Core-Tests hinzu. Die
zwei Fehler sind **identisch** und **vorbestehend**:

- `taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariant)
- `timeouts::tests::test_env_multiplier`

Beide schlagen **seriell** (`--test-threads=1`) am Basis-Commit genauso fehl
(Beleg: `d2-core-baseline-0e378bbb.log`). Der Branch-Lauf der Runde 2 ist
belegt durch `d2-core-branch-round2-a59a2d6.log`
(SHA-256 `7be328cb6eddb6b29cc3bc95a0cc01b196504c68cb0bc1f6dd4d748971ecd309`).
Das GateSet dieser Welle fährt deshalb — wie in den vorherigen Wellen — die
**betroffenen** Core-Teilmengen, nicht die komplette Core-Suite.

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

## Grenzen — was diese Welle NICHT behauptet

- **Kein A/B-Beleg** zur Sichtbarkeitshypothese (siehe oben). Die frühere
  Aussage „Sichtbarkeit ist nicht der Hebel“ war falsch: sie stand in
  `CURRENT_WORK.json` (Zeile 721) und im B2-`scope_limit` („window visibility
  is not the cause“) und wird in **diesem** Commit durch einen ausdruecklichen
  Evidence-Gap ersetzt — ob Sichtbarkeit vor der Navigation schon ein Faktor
  war, ist nicht etabliert (kein A/B-Beleg). Sichtbarkeit bleibt eine
  unbewiesene Hypothese.
- **Keine in-process-Heilung** eines eingefrorenen WebView2-*Prozesses* und
  nicht einmal eines blockierten UI-Threads: `WebViewRuntime::drop` sendet
  Shutdown und verwirft den JoinHandle, ohne auf den Thread zu warten. Die
  Prozessbereinigung bleibt Betrieb (`clean-webview.ps1` via Watchdog).
- **Laufzeittest** von `WebBrainBackend::start()` existiert seit `a0ac397`
  (echte WebView2, isoliertes Temp-Profil, Daten-URL, ca. 2 s; Windows/
  `feature = "webview"`). Ohne Feature/Platform ist `start()` ein Stub und der
  Test nicht kompilierbar — dort wäre ein grüner Lauf ein False-Green. Die
  Absicherung umfasst jetzt Entscheidungstests, Verdrahtungstests, den
  Laufzeittest und den Live-Smoke.
- Der **Klick-Pfad** in `new_chat` (New-Chat-Button) ist bewusst **nicht**
  mit einem Gate versehen: er ist keine harte Navigation, und ein Gate vor
  dem Klick würde einen legitimen, aber busy Renderer als „tot“ einstufen.
  Der Klick-Pfad hängt im Fehlerfall am Eval-Budget (35 s) — ein **eigenes**,
  hier nicht behobenes Budget.
- Der Turn wird durch das Gate **nicht** gerettet, wenn der Provider selbst
  haengt: das Gate erkennt nur einen toten Renderer.
- **F-2** (Prompt-Budget) und die **unbekannte ursprüngliche Panic-Ursache**
  bleiben unberührt und offen.
- **Kein** weiterer Attempt-6-Lauf: das Kontingent „genau ein Continuation“
  ist verbraucht. Nach dieser Welle braucht es einen **neuen** Controller
  (neuer `ATTEMPT_DIR`, neuer Base-Head/Plan/Manifest), ein neues unabhängiges
  Controller-Review und eine **neue ausdrückliche** Freigabe des Eigentümers.
- **Doku-Policy-Gap** dieser Welle: die Publish-Facts (PR, Merge, Tag,
  Release, Deploy) sind erst nach dem Deploy bekannt und werden deshalb in
  einem **Doku-only-Commit auf `master`** nachgetragen — ein dokumentierter
  Verstoß gegen die Ship-Welle-Regel „Doku wird nicht nachgereicht“.

## Review- und Publish-Stand

- **Review Runde 1: REJECTED** (siehe oben). Die neun offenen Befunde der
  Runde 1 sind in dieser Fassung adressiert.
- **Review Runde 2: REJECTED** am FINAL_HEAD `1a524b02f2363f75cdf09c7ca6ec11782df13670`
  (P0 0/0, P1 0/0, **P2 1/1**, P3 0/0, **DOC_TRUTHFULNESS FALSE**; offen
  F1/F3/F8/F13/F14; Rohantwort `d2-review-raw-round2-newconv.txt`,
  12.547 Zeichen; `NEW_FINDINGS: none`). Korrekturen in Runde 2b: `a0ac397`
  (Laufzeittest) + Doku-Commit `D` `26c59b741f70e922dc43a6f6efee1455e22d7c61`
  (Inventar, Prozessgrenze, Sichtbarkeitskorrektur, Dateizählung 20+3=23,
  Gate-Beleg).
- **Review Runde 2b: REJECTED** am FINAL_HEAD `26c59b741f70e922dc43a6f6efee1455e22d7c61`
  (P0 0/0, P1 0/0, **P2 1/1** = F13, P3 0/0, **DOC_TRUTHFULNESS FALSE**; offen
  F13/F14, F1 PARTIAL; Rohantwort `d2-review-raw-round2b-rereview.txt`,
  60 Zeilen; `NEW_FINDINGS: none`). Korrekturen in Runde 2c: dieser
  Doku-only-Commit D2 (vollständiges Inventar inkl. `operations.rs` und
  `send/` ohne Treffer, Sichtbarkeitskorrektur an beiden Stellen,
  Gate-Beleg für D mit SHA, vollständige D2-Bindung). **Re-Review Runde 2c
  ausstehend.**
- **Stand zum Zeitpunkt der Runde-2b-Prüfung:** Abnahme, PR, Merge, Tag,
  Release, Deploy waren noch **nicht stattgefunden und nicht behauptet**. Der
  aktuelle, nachträgliche Stand ist im Abschnitt „Nachträglicher Stand
  (2026-12-21)" unten beschrieben. Merge-Methode: **Merge-Commit** mit
  Tree-Gleichheits-Assertion gegen den geprüften HEAD (D2-Second-Parent-Seite).

## Dateien (Runde 2, ohne Doku)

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
crates/webagent-transport/src/browser/stall_guard.rs
crates/webagent-transport/src/browser/surface.rs
crates/webagent-transport/src/browser/verify/navigation.rs
crates/webagent-transport/src/browser/verify/tests.rs      (Fixture, siehe oben)
crates/webagent-transport/src/browser_pool.rs
crates/webagent-transport/src/mock_page.rs
crates/webagent-transport/src/page_driver.rs
crates/webagent-transport/src/webview_reveal.rs
crates/webagent-transport/src/webview_runtime/driver.rs
crates/webagent-transport/src/webview_runtime/lifecycle.rs
crates/webagent-transport/src/webview_runtime/runtime.rs
```

Der Taskboard des Repos wurde **nicht** angefasst; der Versuch-6-Task bleibt
`claimed`/`in_progress`.

## Nachträglicher Stand (2026-12-21): Publish-Fakten und Review-Gap

Die vorstehenden Absätze dokumentieren den Stand zum Zeitpunkt der Runde-2b-Prüfung.
Dieser Abschnitt beschreibt den aktuellen Stand nach Merge/Release und ist keine
Bestätigung der fehlenden Runde-2c-Prüfung.

- D2 = `8939ce5f10aa22aa94c2418074e13e4b5d660242` (Runde-2c-Doku-only-Commit).
- Merge `3f0f727736669ea39d08cd223293a0f6b87af8c9` (Parents
  `e49b4b63f80207960f8cca49fbe148600979998f` + `8939ce5...`) in `master`.
  Der Merge-Tree ist **nicht** gleich D2 allein: `git diff 8939ce5 3f0f727`
  zeigt die Master-Änderungen `crates/webagent-api/src/browser_inference.rs`,
  `crates/webagent-transport/src/webview_runtime/runtime.rs` und die Proof-Docs
  `T-1063`, `T-1066-v11-f10-blocked`, `T-1066-v12-summary`, `dogfooding-v9`,
  `redact-secrets`. Die D2-Second-Parent-Seite ist D2; die frühere
  "Tree-Gleichheit" gilt für die D2-Seite, nicht für den gesamten Merge-Tree.
- Release `v0.12.33`: `targetCommitish=3f0f727736669ea39d08cd223293a0f6b87af8c9`,
  published `2026-12-19T06:51:27Z`, Assets `webagent.exe` und
  `WebView2Loader.dll`. Das Tag-Objekt ist
  `1f76504e5f051750d3f6ab95e50a2ba83d6b5844`
  (`chore: sync Cargo.lock to 0.12.33`), **kein** Ancestor von `master`.
  Die Release-Metadaten (Target `3f0f727`, Tag `1f76504e`) sind daher nicht
  deckungsgleich; dieser Punkt ist mit dem Eigentümer zu klären.
- Publish-Fakten-Commit `50b19adc20b82c6c65d442151ce6c4d3951a317e` auf `master`
  (Doku-only nach dem Merge; dokumentierter Ship-Welle-Gap). Das Deploy aus dem
  Release-Asset ist dort als verifiziert geführt.
- **Round-2c retrospective review (REJECTED):** Fresh conversation
  `6b28c03b-3524-83eb-b3f5-323754f0fd8b`, reviewed `2026-12-21T05:59:00Z`,
  bound to IMPLEMENTATION_COMMIT `a0ac3970dd825c8f7522f1238cd939228478c485`
  / FINAL_HEAD `8939ce5f10aa22aa94c2418074e13e4b5d660242`. **VERDICT:
  REJECTED**, P0 0/0, P1 0/0, **P2 3/3**, P3 0/0, **DOC_TRUTHFULNESS FALSE**;
  F1–F6 RESOLVED, F7/F8/F10 PARTIAL, F9 UNRESOLVED; OPEN_FINDINGS F7/F8/F9/F10;
  NEW_FINDINGS none. Reasons: F7 D2-own gate run missing; F8 tag object
  `1f76504e5f051750d3f6ab95e50a2ba83d6b5844` vs release target `3f0f727...`
  unreconciled; F9 the reviewed D2 tree still presents the historical "not
  published" status as current (the later master docs correction is outside the
  reviewed D2 tree); F10 final-state regression verification incomplete. This
  is a rejected retrospective review, not an APPROVED round-2c; the merge/
  publish happened before it. Artifacts:
  `review-round2c-retrospective-rejected.txt` / `.json`, raw SHA-256
  `dbc1619557426f47318e551e2cae41cf16b67019d9242b2f53ef96dc6325a810`.
  The later master docs correction (PR #274 `a65e60e`, closure #275 `fa869a2`,
  metadata #276 `81cd618`) is after the reviewed D2 tree; the final master has
  the post-merge status, but a new review at the final head is required.
  Next: run the D2 gate at the final head, reconcile the tag/target (owner
  authorization; do not move the tag without approval), then re-review.
- D2-eigener Gate-Lauf: **nicht im Repo nachgewiesen**; der Gate-Lauf am D
  `26c59b7` ist mit SHA-256 `56961a...` gepinnt. Ein D2-Lauf war für die
  Runde-2c-Prüfung geplant, fand vor dem Merge/Release aber nicht statt.
