**Referenz.** Beleg der B2-Welle `fix/local-only-static-command-chain`; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# B2 — Local-only-Shell-Policy: statische Kommandoketten (2026-12-18)

Behebung des Blockers B2 aus dem Dogfooding-Versuch 6: die Local-only-Policy
verweigerte eine **statische** Repo-Inspektionskette als „Dynamischer
Kommandoaufruf“. Der Worker konnte den Repo-Zustand nicht inspizieren und
der Lauf endete nach 12 Runden ohne Textabschluss.

## Bindung

- Branch: `fix/local-only-static-command-chain`
- Basis: `57f1a89831250043bc248d6346117b45be0d4177` (master nach PR #237)
- Implementierungs-Commit: `51c47ef9d1eae17568e55372de65c3cea0d10ab3`
- Version: `0.12.32`
- Gate-Summary: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-51c47ef\b2-gates.json`
  (SHA-256 `5985f6755b92637543a102799cf869eb4a94bd292c988aa7180c69d73bcfa734`)
- Ausloeser-Beleg: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\attempt-6-outcome-20261217.md` §B2
  sowie `attempt-6-tight-continuation/stderr.log:61`

## Ausloeser

Der Deny im Lauf vom 2026-12-17 (HTTP `502`, `Agent-Loop: max_rounds=12 erreicht
ohne Textabschluss`, Worker `rust_coder` auf `gemini`):

```text
[shell_policy] DENY (Local-only-Modus: Dynamischer Kommandoaufruf ist im
Local-only-Modus gesperrt): Set-Location -LiteralPath 'C:\...\sdlc-dogfooding-origin-master-...';
git branch --show-current; git status -s;
(Get-Content 'crates\webagent-api\src\browser_inference.rs' | Measure-Object -Line).Lines;
Select-String -Path 'crates\webagent-api\src\browser_inference.rs' -Pattern 'serde_json|Error|brain|json|parse'
```

Die Kette enthaelt keine Variable, keine Konstruktion und keinen Aufruf eines
berechneten Kommandos — sie ist statisch und read-only.

## Ursache

Zwei Fehler in `crates/webagent-core/src/shell_policy.rs`, die zusammen den
Deny erzeugten:

1. **Falsche Klassifikation.** `local_only_dynamic_invocation_denial` verlangte,
   dass der erste Token einer Pipeline-Stufe eine Klammer *enthaelt*
   (`token.contains('(')`). Damit war **jeder** statische Klammerausdruck ein
   „dynamischer Kommandoaufruf“ — `(Get-Content X | Measure-Object -Line).Lines`
   fiel darunter.
2. **Nicht klammerbewusste Zerlegung.** `pipeline_stages` trennte an jedem `|`,
   auch innerhalb einer Klammergruppe. Die Kette wurde dadurch zu zwei halben
   Stufen (`(Get-Content …` und `Measure-Object -Line).Lines`); die erste Stufe
   sah wie ein dynamischer Aufruf aus. `split_statements` und
   `split_posix_statements` trennten ebenfalls an `;`/`&` innerhalb einer Gruppe.

Zusaetzlich sah die **generische** Denylist nur den ersten Token einer Stage:
`(Remove-Item C:\data -Recurse -Force)` fiel durch, weil der Stage-Token
`(remove-item` war und `token_is_one_of` daran scheiterte.

## Fix

| Stelle | Aenderung |
|---|---|
| `split_statements` | Trenner (`;`, `&&`, `\|\|`, Zeilenumbruch) nur noch ausserhalb von Klammergruppen |
| `split_posix_statements` | dito; `&` und `;` innerhalb einer Gruppe trennen nicht |
| `pipeline_stages` | Pipe-Trennung nur noch ausserhalb von Klammergruppen |
| `local_only_dynamic_invocation_denial` | nur noch ein fuehrendes `$`/`@` gilt als dynamisch |
| `local_only_call_operator_denial` | neu: `&` mit dynamischem Ziel (`$`, `@`, `(`) wird gesperrt |
| `local_only_parenthesized_group_denial` | neu: Inhalt **jeder** Klammergruppe wird rekursiv gegen dieselbe Local-only-Policy geprueft (Statement- und Stage-Ebene) |
| `local_only_group_suffix_denial` | neu: hinter einer fuehrenden Gruppe ist nur eine reine Property-Kette erlaubt; ein Methodenaufruf (`.Kill()`) ist gesperrt |
| `deny_label_for_parenthesized_groups` | neu: die generische Denylist prueft Klammergruppen ebenfalls rekursiv |
| `local_only_inline_stage_is_unverifiable` | eine fuehrende Klammergruppe im Inline-Wrapper-Text wird ueber ihren **Inhalt** geprueft, nicht ueber das opake Klammer-Token |

### Keine pauschale Tiefensperre

Die Rekursion prueft **jede** Ebene vollstaendig; es gibt keine Regel der Art
„alles mit `depth > 0` ist verboten“. Erst an der Rekursionsgrenze
(`MAX_WRAPPER_DEPTH = 3`, beim Erreichen der Grenze) wird fail-closed
gesperrt. Belegt durch die Regressionstests: drei Verschachtelungsebenen sind
erlaubt, eine verbotene Form bleibt auch tief unten verboten.

### Schmale Allowlist fuer fuehrende Gruppen

Eine fuehrende Klammergruppe ist ein **Wertausdruck**. Erlaubt sind
ausschliesslich Property-Zugriffe (`.Lines`, `.Length`, `.Count`) und nichts
darueber hinaus — kein Methodenaufruf, kein weiterer Aufruf, kein Kommando.
Das ist bewusst schmal: die Alternative waere eine Grammar fuer
PowerShell-Ausdruecke, die es im Repo nicht gibt.

## Was gesperrt bleibt (negativ, regressionstestet)

| Form | Sperrgrund |
|---|---|
| `& $cmd push` | dynamischer Kommandoaufruf |
| `& (Get-Command git).Source push` | Aufruf hinter einem Klammerausdruck |
| `(& $cmd)` | dynamischer Kommandoaufruf |
| `(git push)`, `(git fetch)` | Git-Remote-/Publikationskommando |
| `Write-Output (git push)`, `echo (git push)` | Git-Remote-/Publikationskommando |
| `(echo ok & git push)` | Git-Remote-/Publikationskommando (innerhalb der Gruppe) |
| `bash -c "(echo ok & git push)"` | Git-Remote-/Publikationskommando |
| `powershell -c "Write-Output (git push)"` | Git-Remote-/Publikationskommando |
| `(Get-Process).Kill()` | Methodenaufruf auf einem Klammerausdruck |
| `(Get-Content x` | unausgeglichene Klammergruppe (fail-closed) |
| `(Remove-Item C:\data -Recurse -Force)` | generische Denylist: rekursives Remove-Item |
| `Add-Type`, `New-Object`, `new` | Inline-Code-Lader |
| `ni System.Diagnostics.Process` | **erlaubt** — `ni` ist `New-Item`, nicht `New-Object` |
| `New-PSDrive -Name z -Root '' Alias` | Provider-Wechsel in `Alias:`/`Function:`/`Filter:` |
| `git branch master`, `git checkout -B master` | master-Anlage/-Verschiebung |
| `git branch -d $name` | dynamisches Branch-Ziel (fail-closed) |

Der Strict-Modus (`WEBAGENT_SHELL_STRICT=1`) sperrt die Kette weiterhin: Pipes
und Gruppierungen bleiben dort verboten. Die Lockerung gilt ausschliesslich
fuer den Local-only-Modus.

## Regressionstests

Sechs neue Tests in `crates/webagent-core/src/shell_policy.rs`:

- `local_only_allows_static_parenthesized_value_expressions` (positiv, 10 Kommandos; enthaelt die exakte Attempt-6-Kette)
- `local_only_blocks_commands_hidden_in_parenthesized_groups` (negativ, 24 Kommandos)
- `local_only_unterscheidet_ni_von_new_object` (negativ + positiv)
- `denylist_sees_commands_inside_parenthesized_groups` (negativ, 4 Kommandos)
- `strict_mode_still_denies_parenthesized_chains` (negativ)
- `splitter_behalten_gruppen_zusammen` (Zerlegung)

## Gates

12/12 gruen am Implementierungs-Commit `51c47ef9d1eae17568e55372de65c3cea0d10ab3`
(HEAD vor und nach jedem Gate unveraendert, Status davor und danach clean):

| Gate | Ergebnis |
|---|---|
| `loader_repair` | Exit 0 (fail-closed Loader-Reparatur mit `-CargoTargetDir`) |
| `cargo_fmt_check` | Exit 0 |
| `core_shell_policy_tests` | **79 passed / 0 failed** |
| `focused_b2_shell_policy_tests` | **6 passed / 0 failed** |
| `core_tool_runner_tests` | **8 passed / 0 failed** |
| `core_worker_pool_tests` | **12 passed / 0 failed** |
| `core_clippy` | sauber (`-D warnings`) |
| `api_tests` | **224 passed / 0 failed** |
| `root_tests` | **26 passed / 0 failed** |
| `root_clippy` | sauber (`-D warnings`) |
| `api_clippy` | sauber (`-D warnings`) |
| `committed_diff_check` | Exit 0 |

Gate-Runner: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2_gate_runner.py`
(abgeleitet aus `feature_gate_runner.py`, gleiches fail-closed Protokoll: argv,
cwd, HEAD/Status vor und nach, Exit-Code, Logpfad, Log-SHA-256, semantische
Testzahlen; ein Gate mit null gelaufenen Tests gilt als Fehlschlag).

Der Lauf am **finalen HEAD** (dieser Doku-Commit) entsteht erst nach diesem
Commit; er wird als `b2-gates-final-<Kurz-HEAD>` eingefroren und ist ueber das
unabhaengige Review-Artefakt hash-pinned gebunden.

### Vorbestehende, nicht von dieser Welle verursachte Fehler

Die vollstaendige Core-Suite zeigt am Implementierungs-Commit **733 passed /
3 failed** (paralleler Lauf). Die drei Fehler sind vorbestehend und beruehren
`shell_policy.rs` nicht:

- `taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariante)
- `timeouts::tests::test_env_multiplier` (lokaler `brain_score`-p95-Cache)
- `account_slots::tests::fill_missing_emails_from_order_labels_logged_in_slots`
  (flaky parallel, besteht seriell und isoliert)

Der Gate-Satz dieser Welle laeuft die Core-Suite nicht als Ganzes, sondern die
betroffenen Core-Teilmengen — genau wie in den vorherigen Wellen.

## Grenzen

- Local-only bleibt eine **Policy**, keine OS-Sandbox. Nicht statisch
  pruefbare Benutzer-Aliase, unbekannte Interpreter und zur Laufzeit gebildete
  Environment-Namen bleiben ausserhalb der statischen Analyse.
- Die Rekursion hat eine Tiefengrenze (`MAX_WRAPPER_DEPTH = 3`); an der Grenze
  wird fail-closed gesperrt, nicht erlaubt.
- Eine fuehrende Klammergruppe ist nur mit einer reinen Property-Kette
  zulaessig. Mächtigere Ausdruecke (Methodenaufrufe, Indexer, berechnete
  Properties) bleiben gesperrt.
- **B2 ist mit dieser Welle im Branch behoben, aber noch nicht veroeffentlicht.**
  Merge, Tag, Release und Deploy werden erst behauptet, wenn sie stattgefunden
  haben; bis dahin ist der Stand ungeprueft und unreviewt.
- **Kein weiterer Attempt-6-Lauf.** Das Kontingent „genau ein Continuation“ ist
  verbraucht; ein weiterer Lauf braucht eine ausdrueckliche Eigentuemer-Freigabe
  **und** setzt einen neuen Controller, ein neues Review und eine neue
  Freigabe voraus.
- D-2 (WebView2-Freeze der NOACTIVATE-Kacheln, rund 20 % SSE-Fehlschlagquote
  in 5 Laeufen) ist **offen** und von dieser Welle nicht beruehrt. Die
  Fenstersichtbarkeit ist nicht die Ursache: geparkte Fenster werden fuer den
  Turn hereingeholt (`reveal_for_turn`), der gemessene Fehler war ein
  Renderer-Stall. Der Fix gehoert in eine eigene Welle (Transport/Relay).
