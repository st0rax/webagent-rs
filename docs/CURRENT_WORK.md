## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/managed-tool-reframe-runtime`; Runtime-Härtung `fd1c86d14b219f5ea079002d070c3a0714e31576` (Code `5dc504799fb9365a551537e6ba655055aa442e88`, Fail-closed `386a04516d62ef2467f93e6e22bdc159de09bd89`, Evasion-Fixes `58760edd561f308ebfcd54d8e66fb1eb6be2e0be`, Heredoc-Abgrenzung `cba14279efff0d2bb3665582ec68c7097e0b6186`, Proof-Banner `7a2497416bad7ace07db4d52d15b210a855e4616`, Fix-Runde 1 `422e8b268f83ead4c4850163ba8a8a2976e4ddce`, Fix-Runde 2 `ec191b6fb8ff8c1b15d07588d5c463333d329682`, Fix-Runde 3 `fd1c86d14b219f5ea079002d070c3a0714e31576`, Fix-Runde 4 `863d9b0a165dd98aab622004d190713ba5ffe8bc`, Fix-Runde 5 `172b97fa4f3871d85e4c8fab36fbf5ae8c7622af`, Fix-Runde 6 `f40b0ad2e0d0e4bdf81616b662db7fa11c0f8558`, Fix-Runde 7 `d75f5664327681c42f95f3a38ce9cb90a5a8e6cb`, Fix-Runde 8 `9a4e81e1e391d5ef3601d8b3acddd079793d055d`, Fix-Runde 9 `52da677e74530d8ab920f8ff41aae575e1885474`) — Basis `18fcfffe62bc978575973c04a95f3114fbca2324` / `origin/master` @ `6366324cc18df8ff212cb4f54e906056443ca7ee`
- **Status:** Die Local-only-Laufzeit ist für den Versuch-6-Continuation implementiert, committed, gepusht und lokal verifiziert: Local-only überschreibt widersprechende Rollen-Prompts, blendet die Autoresearch-/Discovery-Tools aus, begrenzt die rohen Worker-Versuche auf 8, macht einen fehlgeschlagenen oder verweigerten Worker terminal, verfolgt jeden rohen `message_agent`-Versuch, sperrt Remote-/Publish-/Deploy-Kommandos sowie direkte `.git`-Schreibpfade. Das **externe READ-ONLY-Review der Runde 8** (gebunden an den Implementierungs-Commit `52da677` und den finalen HEAD `c2c5a85`, 2026-12-16T17:55:00Z) hat **alle 15 Befunde als `RESOLVED` bestätigt** — darunter der P1 der Runde 7 (`classify_completion()` liefert bei sichtbarem Stop-Knopf jetzt immer `Continue`, unabhängig vom Textzustand) — und den Gesamtstand dennoch wegen **eines** P3 abgelehnt (`REJECTED`, 0 P0 / 0 P1 / 0 P2 / 1 P3, `DOC_TRUTHFULNESS: FALSE`): **DOC-1** — zwei Risiken in `docs/CURRENT_WORK.json` behaupteten am finalen HEAD noch, die Runde-7-Bestätigungsprüfung stehe aus, obwohl sie am 2026-12-16T15:07:00Z bereits mit `REJECTED` abgeschlossen war. Das ist mit diesem Doku-Commit geschlossen: die beiden Risiken nennen jetzt den tatsächlichen Review-Stand (Runde 7 und Runde 8 abgeschlossen, Runde 9 steht aus), die Review-Historie führt die Runde 8, und die Markdown-Risikoliste nennt denselben Stand. Der **Gate-Lauf am Implementierungs-Commit `52da677` ist 13/13 grün** (eingefrorener Beleg: `C:\\Users\\lonov\\AppData\\Local\\Temp\\opencode\\sdlc-dogfooding-run-20261214-211351\\runtime-final-gates-v5-52da677\\summary.json`, SHA-256 `77db2e28327397c9e289bd769f513b0769cb8034953277d2ba626cb66a0d4e49`). Merge, Tag, Release und Deployment sind weiterhin **nicht** erfolgt
- **Naechste Aktion:** Unabhängige READ-ONLY-Bestätigungsprüfung (Runde 9) gegen den finalen HEAD einholen — kompakt und mit Bindung an den Commit-Stand auf GitHub; bei `APPROVED` Manifest, Release-Build und Controller-Repin aus diesem HEAD erzeugen, dann Publish-Welle (Branch-Push, PR, Merge nach `master`, Tag, GitHub-Release-Asset, Spielewiese-Deploy) und anschließend genau einen Versuch-6-Continuation starten
- **Freigabegrenze:** Der Eigentümer hat am 2026-12-15 ausdrücklich **Push, Merge, Tag, Release, Deployment und PR freigegeben**; Ziel ist eine zeitnahe Veröffentlichung und ständige Abrufbarkeit des Stands über GitHub. Voraussetzung bleibt, dass nur geprüfter Stand veröffentlicht wird — der Merge-/Release-/Deploy-Schritt erfolgt erst nach der Fix-Runde, einem grünen Gate-Lauf und einer erneuten unabhängigen Prüfung. Taskboard bleibt `claimed`/`in_progress`, die Abnahme meldet Integration pending

## Laufzeit-Infrastruktur — Local-only-Härtung für Versuch 6

- **Implementierungs-Commits:** `5dc504799fb9365a551537e6ba655055aa442e88` (Code), `386a04516d62ef2467f93e6e22bdc159de09bd89` (Fail-closed-Nachschärfung), `58760edd561f308ebfcd54d8e66fb1eb6be2e0be` (Evasion-Fixes der Abschlussprüfung), `cba14279efff0d2bb3665582ec68c7097e0b6186` (Heredoc-/Here-String-Abgrenzung), `7a2497416bad7ace07db4d52d15b210a855e4616` (Proof-Banner), `422e8b268f83ead4c4850163ba8a8a2976e4ddce` (Fix-Runde 1 gegen Runde 2), `ec191b6fb8ff8c1b15d07588d5c463333d329682` (Fix-Runde 2 gegen Runde 3), `fd1c86d14b219f5ea079002d070c3a0714e31576` (Fix-Runde 3 gegen Runde 4), `863d9b0a165dd98aab622004d190713ba5ffe8bc` (Fix-Runde 4 gegen Runde 5), `172b97fa4f3871d85e4c8fab36fbf5ae8c7622af` (Fix-Runde 5 gegen das externe Review von Runde 4), `f40b0ad2e0d0e4bdf81616b662db7fa11c0f8558` (Fix-Runde 6 gegen das externe Review von Runde 5), `d75f5664327681c42f95f3a38ce9cb90a5a8e6cb` (Fix-Runde 7 gegen das externe Review von Runde 6: dynamische `git branch`-Ziele), `9a4e81e1e391d5ef3601d8b3acddd079793d055d` (Fix-Runde 8: Stop-Knopf-Erkennung, Zustandsautomat, Composer-Blockgröße), `52da677e74530d8ab920f8ff41aae575e1885474` (Fix-Runde 9: harte Invariante — sichtbarer Stop-Knopf sperrt auch das Protokoll-Fast-Path) auf Branch `fix/managed-tool-reframe-runtime`
- **Zweck:** Technische Durchsetzung der Continuation-Zusagen im Runtime-Prozess statt per Prompt: Rollen-Prompt-Override, Autoresearch-/Discovery-Ausblendung, Worker-Cap 8 (roh, inklusive Fehlschlägen und Verweigerungen), Terminalzustand nach dem ersten Fehlschlag, Nachverfolgung jedes rohen `message_agent`-Versuchs, lokale Shell-Allowlist, Publish-/Deploy-Sperre, Cargo-Offline-Zwang und `.git`-Metadatenschutz
- **Operative `.git`-Zusage:** Der Local-only-Modus sperrt **direkte Schreibpfade in `.git`** (Managed-Tools `read`/`edit`/`write` auf `.git`-Pfaden, Aliase, Funktionen, Scriptblöcke, Symlinks, Provider-Scopes) und **strukturelle Git-Schreibwege** (`git worktree add`, `git init`, `git config`, `git remote`, `git push`, `git pull`, `git fetch`, `git submodule`, `git update-ref`, `git symbolic-ref`, `git reset`, `git clone`). Die **normalen lokalen Arbeitsbefehle bleiben erlaubt** (`git status`, `git diff`, `git add`, `git commit`, `git branch`, `git stash`, `git log`, `git show`, `git worktree list`), weil der SDLC-Lauf lokale Commits auf dem Arbeitsbranch verlangt; das Anlegen oder Verschieben von `master` bleibt gesperrt. Diese Formulierung ersetzt die zu absolute Zusage der früheren Prüfrunden
- **Shell-Härtung:** WSL-Innenkommandos (`--`-Sentinel, `--distribution`/`--exec`/`-e`), PowerShell-Schreibaliase (`sc`/`ac`/`clc`/`clear`/`of`/`ni`/`md`/`ri`/`rd`/`ren`/`cp`/`copy`/`mv`/`move`/`tee`/`sp`/…) mit dynamischen Pfadoperanden, `${env:NAME}`-Zuweisungen, erweiterte Git-Umgebung (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_COMMON_DIR`, `GIT_INDEX_FILE`, `GIT_EXEC_PATH`, `GIT_NAMESPACE`, `GIT_EDITOR`, `GIT_PAGER`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_TEMPLATE_DIR`), Composer-/Poetry-Registryabfragen (`--all`/`--available`/`--latest`/`--outdated` sowie `-a`/`-l`/`-o`), Helm `template`/`lint` mit `--repo`, URL-Charts/-Values, `--dependency-update` oder `--dry-run=server`, Schreibpfade hinter Alias, Funktion oder Scriptblock, Alias-Anlage über den PowerShell-Provider (`Set-Item`/`New-Item` mit `Alias:`-Pfad oder `-ItemType Alias`) einschließlich der eingebauten Kurzformen, **Wechsel in einen ausführenden Provider-Scope (`Set-Location`/`cd`/`sl`/`push-location`/`chdir`/`New-PSDrive` nach `Alias:`/`Function:`/`Filter:`, auch dynamisch gebildet wie `Set-Location ('Alias:')`, sowie `-PSProvider Alias`)**, **nicht-literale ItemType-Angaben (`ni -ItemType ('Al'+'ias')`)**, **Ausführungs-Aliase `start`/`saps`/`ii`/`Invoke-Item` sowie `Import-Module`**, **Interpreter-Codeausführung (`python -c`, `node -e`, Skriptdatei als Argument; erlaubt ist nur ein reiner Versions-/Hilfeaufruf — die Modulform `python -m <modul>` ist ausdrücklich **keine** Ausnahme, weil sie Modulcode ausführt)**, **Skriptdatei-Ausführung über Wrapper-Argumente (`bash payload.sh --help`, `powershell payload.ps1 -h`) und über Skriptdateien ohne gelistete Endung (`bash payload --help`)**, **Shell-Steuerwörter als direkte Wrapper-Argumente (`cmd.exe if 1==1 echo`, `bash exec …`)**, **ausführende Windows-Loader (`mshta`, `rundll32`, `regsvr32`, `msiexec`, `wmic`, `schtasks`, `installutil`, `odbcconf`, `reg`, `regedit`)**, **dynamisch gebildete Environment-Ziele (`Set-Item ('env:GIT'+'_DIR') …`)**, Scriptblöcke mit angeklebter Klammer (`ForEach-Object {ac $p value}`) und der Dot-Source-Operator (`.`) als Ausführungstrag
- **Start-Härtung:** Der Local-only-Umgebungsguard läuft zentral in `main()` (vor `chat`, `repl`, `play`, `ui` und `api serve`) und vor jedem Bash-Tool-Aufruf; geerbte `DOCKER_HOST`/`DOCKER_CONTEXT`/`CONTAINER_HOST`/`CONTAINER_CONNECTION`/`PODMAN_CONNECTION`/`NERDCTL_ADDRESS` sowie ein persistierter Remote-Docker-Context werden fail-closed abgewiesen
- **Gates (Lauf am clean HEAD `52da677e74530d8ab920f8ff41aae575e1885474`):** `cargo_fmt_check` ✓ · `core_shell_policy_tests` **73 passed** · `core_tool_runner_tests` **8 passed** · `core_worker_pool_tests` **12 passed** · `api_tests` **217 passed** · `webui_tests` **85 passed** · `transport_tests` **297 passed** · `root_tests` **26 passed** · `core_clippy`/`root_clippy`/`api_clippy`/`webui_clippy` mit `-D warnings` ✓ · `committed_diff_check` ✓ — **13/13 Gates grün**, HEAD vor und nach jedem Gate unverändert, Status davor und danach clean; eingefrorener Beleg: `C:\\Users\\lonov\\AppData\\Local\\Temp\\opencode\\sdlc-dogfooding-run-20261214-211351\\runtime-final-gates-v5-52da677\\summary.json`, SHA-256 `77db2e28327397c9e289bd769f513b0769cb8034953277d2ba626cb66a0d4e49` (Kopie auf `Z:\opencode\sdlc-dogfooding\attempt6-20261215`). Der Lauf am finalen HEAD `c2c5a85` ist ebenfalls 13/13 grün (`runtime-final-gates-v5-c2c5a85/summary.json`, SHA-256 `8115f99806c07079f1a11f7a804649cfc8b4aec3cfcb9da94e636549e81dc6d9`); der Lauf der Fix-Runde 8 am Commit `9a4e81e1e391d5ef3601d8b3acddd079793d055d` ist 13/13 grün (`runtime-final-gates-v5-9a4e81e/summary.json`, SHA-256 `e152b4e6cf338ac102520895e089ee1621cb249aec638252c2f349a2d9f08202`); der Lauf der Fix-Runde 7 am Commit `d75f5664327681c42f95f3a38ce9cb90a5a8e6cb` ist 12/12 grün (`runtime-final-gates-v5-d75f566/summary.json`, SHA-256 `39e3a597b676311d1bd7a59552e56250c37b3e435a1f303f6c068a3d397723cc`). Die Läufe belegen den jeweiligen Fix-Commit und ersetzen den Lauf des jeweils aktuellen Fix-Commits nicht. Der Lauf am **finalen HEAD** (dieser Doku-Commit) entsteht erst nach diesem Commit; er wird als `runtime-final-gates-v5-<Kurz-HEAD>` eingefroren und ist über das Runtime-Manifest und das unabhängige Approval-Artefakt hash-pinned gebunden. Die vollständige Core-Suite zeigt am Implementierungs-Commit **724 passed / 2 failed** (serieller Lauf); die zwei Fehler (`taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariante) und `timeouts::tests::test_env_multiplier`) sind vorbestehend und berühren keine geänderte Datei
- **Review:** Runde 1 — unabhängige READ-ONLY-Prüfung des committed Standes (Session `ses_d84a2be40ffe6zvk5usDCDF3jc`): `APPROVED`, 0 P0 / 0 P1 / 2 P2 / 3 P3. Runde 2 — unabhängige READ-ONLY-Bestätigungsprüfung (Session `ses_d845216f0ffeqOX7EJ0JwW0cB1`, 2026-12-15T22:07:33Z): **`REJECTED`**, 0 P0 / 0 P1 / 2 P2 / 2 P3; geschlossen in Fix-Runde 1 (`422e8b26`). Runde 3 — unabhängige READ-ONLY-Bestätigungsprüfung des Fix-Stands `422e8b26` (Session `ses_d842a3656ffeBjJbHOBUC7wJT2`, 2026-12-15T23:03:20Z): **`REJECTED`**, 0 P0 / 0 P1 / 2 P2 / 2 P3; geschlossen in Fix-Runde 2 (`ec191b6`). Runde 4 — unabhängige READ-ONLY-Bestätigungsprüfung des Standes `0e8165fc` (Session `ses_d83eb6ef1ffeS5G2N1n4bTFSup`, 2026-12-16T00:31:14Z): **`REJECTED`**, 0 P0 / 0 P1 / 4 P2 / 1 P3, dazu `DOC_TRUTHFULNESS: FALSE`; geschlossen in Fix-Runde 3 (`fd1c86d`). Runde 5 — unabhängige READ-ONLY-Bestätigungsprüfung des Standes `0eaf7369` (Session `ses_d8398ffb1ffeV1isRlWbMMODGn`, 2026-12-16T02:32:19Z): **`REJECTED`**, 0 P0 / 0 P1 / 4 P2 / 1 P3, dazu `DOC_TRUTHFULNESS: FALSE`; geschlossen in Fix-Runde 4 (`863d9b0`). Zusätzlich **externes READ-ONLY-Review des Fix-Commits `863d9b0`** mit den Befunden F1–F5; geschlossen in Fix-Runde 5 (`172b97f`). Zusätzlich **externes READ-ONLY-Review des Fix-Commits `172b97f`**: eine reproduzierbare P2-Lücke (Long-Options mit angehängtem Wert); geschlossen in Fix-Runde 6 (`f40b0ad`). **Runde 6 — externes READ-ONLY-Review von `f40b0ad2e0d0e4bdf81616b662db7fa11c0f8558` (gebunden an den finalen HEAD `366034c`, 2026-12-16T08:16:32Z): **`REJECTED`**, 0 P0 / 0 P1 / 1 P2 / 1 P3, dazu `DOC_TRUTHFULNESS: FALSE`** (P2: dynamische `git branch`-Ziele nicht fail-closed; P3: widersprüchliche Freigabeaussagen). Der P2 ist in der Fix-Runde 7 (`d75f566`) geschlossen, der P3 mit dem Doku-Commit der Runde 9. **Runde 7 — externes READ-ONLY-Review von `9a4e81e1e391d5ef3601d8b3acddd079793d055d` (gebunden an den finalen HEAD `06b69a9`, 2026-12-16T15:07:00Z): **`REJECTED`**, 0 P0 / 1 P1 / 0 P2 / 1 P3, dazu `DOC_TRUTHFULNESS: FALSE`** — P1: `classify_completion()` lieferte bei gültigem Protokoll-JSON `Complete` vor der Phasenentscheidung (also auch bei sichtbarem Stop-Knopf); P3: die Doku behauptete die Stop-Invariante als garantiert. Der P1 ist in der **Fix-Runde 9 (`{IMPL[:7]}`)** geschlossen, der P3 mit dem Code-Fix und dem Doku-Commit der Runde 10. **Runde 8 — externes READ-ONLY-Review von `52da677e74530d8ab920f8ff41aae575e1885474` (gebunden an den finalen HEAD `c2c5a85`, 2026-12-16T17:55:00Z): **`REJECTED`**, 0 P0 / 0 P1 / 0 P2 / 1 P3, dazu `DOC_TRUTHFULNESS: FALSE`** — alle 15 Befunde (F1–F13 der Runde 6/7, der P1 der Runde 7 und der P3 der Runde 7) wurden als `RESOLVED` bestätigt; offen war allein **DOC-1** (P3): zwei Risiken in `docs/CURRENT_WORK.json` behaupteten am finalen HEAD noch, die Runde-7-Bestätigungsprüfung stehe aus, obwohl sie abgeschlossen war. Beide Reviews liefen read-only über die ChatGPT-Reviewer-Konversation `https://chatgpt.com/c/6b224f6a-1488-83eb-b895-b44983fe1f3a`; die Rohbelege liegen als `runtime-final-review-confirmation-round7-20261216.txt` (SHA-256 `fe6b9e5e56aaaff8bc1ef26256ca8c7780e85aecc9100b603cae03d36290107f`) und `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\runtime-final-review-confirmation-round8-20261216.txt` (SHA-256 `f4e3e4403d741d1a69792359c8eacac55f52aacd215f239afee952affc525a7f`), die Anfragen als `reviewer-message-round7-compact.txt` und `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\reviewer-message-round8-compact.txt` (SHA-256 `7b559da5bce091cdcf5f94013320aa447977a3a7c2ab64d22b21805eb756f31f`) — beide kompakt und mit Bindung an den Commit-Stand auf GitHub. **DOC-1 ist mit diesem Doku-Commit geschlossen. Runde 9 (Bestätigungsprüfung des finalen HEAD) ist beauftragt; ihr Verdikt wird im Manifest und im unabhängigen Approval-Artefakt getragen.**
- **Lokales Artefakt:** Das GNU-Release `e707ec92ecf69e777d669d4d91f6e775874ec606eedfd5d023220c402adc1e96` (12.507.648 B) wurde aus `172b97f` gebaut und ist nach der Fix-Runde 9 neu zu bauen; die verbindlichen EXE- und Manifest-Hashes stehen anschließend in `runtime-continuation/runtime-manifest.json` und im unabhängigen Approval-Artefakt. `WebView2Loader.dll` bleibt SHA-256 `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`. Werkbank-Artefakt bis zur Freigabewelle — kein öffentliches Release ohne grüne Gates und erneute Prüfung
- **Bekannte Grenze:** Local-only bleibt eine Policy, keine OS-Sandbox. Die Codeausführungsformen der Interpreter sind gesperrt (Ausnahme: nur ein reiner Versions-/Hilfeaufruf; die Modulform ist bewusst gesperrt), statische .NET-Aufrufe (`[Typ]::Methode(...)`) sind gesperrt, und ein umbenanntes Cargo-Binary wird wie `cargo` behandelt (Offline-Zwang, fail-closed bei unerkanntem Subcommand). Build-Targets (z. B. `cargo build` eines projektspezifischen Build-Skripts), nicht bekannte Benutzer-Aliase und Environment-Variablen, deren Name zur Laufzeit aus einem beliebigen Ausdruck entsteht, bleiben außerhalb der statischen Prüfbarkeit; der Start-Guard deckt jedoch alle lokalen Frontends ab. In der vollständigen Core-Suite sind zwei `account_slots`-Tests flaky: sie teilen sich globale Dateien (`email_order_path()`, `registry_path()`) und rennen bei parallelem Testlauf; sie bestehen isoliert und bei serieller Ausführung. Die geänderten Dateien (`shell_policy.rs`) sind davon nicht betroffen

## Laufzeit-Infrastruktur — Managed-Tool-Reframe

- **Implementierungs-Commit:** `2eeb810e75eaa744e50fa86f36641d06645089ca` (`OpenCode Supervisor <opencode@webagent.local>`)
- **Beleg:** [managed-tool-reframe-20261214.md](proofs/supervisor/managed-tool-reframe-20261214.md)
- **Unabhängiger Review:** [managed-tool-reframe-review-20261214.md](proofs/supervisor/managed-tool-reframe-review-20261214.md) — keine Blocker/High/Medium/Low-Funde, `VERDICT: APPROVED`
- **Ursache:** `run_managed_tool_turn_with_session` framt nach Tool-Ergebnissen nur den rohen Continuation-Text; dadurch fehlten `message_agent` und die Autoresearch-Tools nach der ersten Runde
- **Fix/Test:** `continued_prompt(...)` rahmt jede Fortsetzung mit denselben Tool-Schemata; Regressionstest `continued_prompt_reframes_tool_schemas`
- **Gates:** `cargo +stable-x86_64-pc-windows-gnu test --locked -p webagent-api --lib` = **208 passed, 0 failed**; Package-Clippy mit `-D warnings` = grün; Release-Build = grün (14m 51s)
- **Lokales Artefakt:** `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\runtime-reframe\webagent.exe`, SHA-256 `56c317c50a3ae047aac1e81aa931504ab2513353e802612a068e7baaa35c9b16`; Loader-SHA-256 `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`
- **Reichweite:** Nur lokale Werkbank-Laufzeit; kein Release/Deployment. Batchweise `message_agent`-Aufrufe werden derzeit sequenziell ausgeführt und sind kein Gleichzeitigkeitsbeleg

## Laufzeit-Infrastruktur — Prompt-Budget

- **Implementierungs-Commit:** `0f3713e2e75a0dd6e2548707c2c471e1201f909a` (`OpenCode Supervisor <opencode@webagent.local>`)
- **Incident-Beleg:** Versuch 4 endete nach echter Delegation an `designer`, `dokumentator` und `github_pfleger` mit HTTP `502`; **39.449** gesendete Zeichen bei Gemini's gemessener Grenze von **24.000**
- **Ursache:** Die frühere Kappung budgetierte nur den Inhalt, nicht das feste Tool-Schema-Framing und die akkumulierten Worker-Ausgaben
- **Fix:** Vollständiger gesendeter Prompt wird gegen `max_prompt_chars_for(brain)` budgetiert; Originalaufgabe und Beobachtungen erhalten getrennte Head/Tail-Budgets, damit die Aufgabe und der jüngste Worker-Output erhalten bleiben; jeder Framingpfad ist fail-closed
- **Beleg:** [prompt-budget-20261215.md](proofs/supervisor/prompt-budget-20261215.md)
- **Unabhängiger Review:** [prompt-budget-review-20261215.md](proofs/supervisor/prompt-budget-review-20261215.md) — Erst-Review `REJECTED`, alle Findings behoben, Re-Review ohne Blocker/High/Medium/Low und `VERDICT: APPROVED`
- **Gates:** fokussierte `agent_tools`-Tests **12 passed, 0 failed**; `cargo +stable-x86_64-pc-windows-gnu test --locked -p webagent-api --lib` = **214 passed, 0 failed, 0 ignored**; Package-Clippy mit `-D warnings` = grün; GNU-Release-Build = grün (4m 57s)
- **Lokales Artefakt:** `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\runtime-budget\webagent.exe`, SHA-256 `cdfec447340c1a1b71bd025dfb76c9342ebd68f3b1e79c8d1ac58005839be406`; Loader-SHA-256 `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`; Manifest-SHA-256 `d2a0566d6b5a20eb622555f9cf5b1f867901177eb95fc3efb80312408350b0a7`
- **Versuch-5-Vorbereitung:** Die sieben resumierbaren Rollen-Session-Referenzen wurden mit Hash und Inhalt nach `attempt-5-budgeted-tools-fresh-sessions\session-backups` kopiert und entfernt; Konfigurationen und Transkripte blieben erhalten. Reset-Beleg: SHA-256 `abe70ba43c75ada1bba48feb4e1c4ea708e2ecbe597dea3a2f25e633cff9c725`
- **Kanonik-Hash-Korrektur:** Der ursprüngliche Preflight-Hash `2f7f6c14…e342f4` war methodisch falsch, weil `strip()` die Statusspalte der ersten Zeile entfernte. Der byte-exakte Rohwert des unveränderten 29-Zeilen-Status ist `e356e47c69a24d937232564e146721e8fe7caa3ccfba9637520525c6b306793e`; keine Statusdatei wurde nach dem Versuch-4-Preflight verändert. Korrekturbeleg: `attempt-4-reframed-tools-fresh-sessions\preflight-correction.json`, SHA-256 `a87f992b81d2e877d229d0f1e92112182cfca7fd91f30f2e1e5de0a463722b3c`
- **Reichweite:** Nur lokale Werkbank-Laufzeit; kein Release/Deployment. F-2 und die unbekannte Ursache des ursprünglichen Panics bleiben offen

## Dogfooding — Versuch 5

- **Klassifikation:** `incomplete_not_accepted_not_successful_sdlc`; HTTP `200`, aber kein `REVIEW_OK`, keine unabhängige Acceptance, kein Taskboard-Abschluss und kein gemergter Stand
- **Delegationen:** 12 Worker-Aufrufe gestartet, 8 erfolgreich, 4 fehlgeschlagen — `designer` 4/3, `dokumentator` 4/3, `github_pfleger` 3/2, `rust_coder` 1/0; `reviewer` und `acceptance_agent` 0/0. `rust_coder` wurde versucht und scheiterte; Review und Acceptance wurden nie aufgerufen
- **Blocker:** `call_21: tool_error: Agent-Loop: max_rounds=12 erreicht ohne Textabschluss` und `call_22: tool_error: max_worker_calls=12 erreicht`; `call_21`/`call_22` sind unverändert übernommene Tool-Labels, nicht als ordinale Aufrufzähler belegt
- **Zählersemantik:** Peer-Prompt vor Workerlauf und Agent-Antwort nur nach Erfolg erlauben die Rekonstruktion 12 gestartet / 8 erfolgreich / 4 fehlgeschlagen. `max_rounds=12` stammt aus einem Workerpfad; der Orchestrator nutzte ungefähr 9 von 24 Runden
- **Nebenbefund:** Zwei Self-Research-Profil-Locks (`os error 32`); Autoresearch lief weiter, daher sekundärer Harness-Befund. Kein neuer Self-Research-Wiki-Eintrag für `20261214` erhalten; der Kandidat entspricht dem historischen Lauf `20261213-044159`
- **Zielzustand:** Branch `feature/SDLC-DOGF-01-brain-json-size-limit` auf unverändertem Basis-HEAD `6366324cc18df8ff212cb4f54e906056443ca7ee`, Working Tree sauber; keine Implementierung oder Doku-Commits
- **Cleanup:** 9 PIDs erfasst, 0 Survivors, 0 neue Target-Runtime-Prozesse; Bridge PID `7056` erhalten; Kanonik-Hash unverändert `e356e47c…6793e`
- **Beleg:** [dogfooding-attempt-5-20261215.md](proofs/supervisor/dogfooding-attempt-5-20261215.md) und [dogfooding-attempt-5-20261215.json](proofs/supervisor/dogfooding-attempt-5-20261215.json), JSON-SHA-256 `d25d6ef92c755899d2ac5da4d535deb25c13d6c7d977cd51e5ff614bf0666413`; [Konsistenzprüfung](proofs/supervisor/dogfooding-attempt-5-consistency-20261215.json), SHA-256 `62dc8a41aa81db6a50b17de9ee180de97faa245c3810eebf90dfcd4c88ccc532`, 28/28 Prüfungen bestanden
- **Unabhängige Prüfung:** abgeschlossen, read-only, Session `ses_d88f5e03effeFJA9cN6CE7Vn5u`; Empfehlung **`CONTINUE_WITH_TIGHT_PROMPT`**. Der bisherige Per-Response-Rollencheck ist für Continuationen ungeeignet und wird durch einen attempt-übergreifenden semantischen Gate ersetzt

## Supervisor-Reparatur — Panic-Hook Fail-Fast-Diagnose

- **Implementierungs-Commit:** `3105f713e11aac0752c5a781c732bee5bb7342f7` (`opencode <opencode@webagent.local>`)
- **Beleg:** [panic-hook-failfast-diagnostics-20261213.md](proofs/supervisor/panic-hook-failfast-diagnostics-20261213.md)
- **Supervisor-Agent/Modell:** OpenCode / `MiniMax-M3.1-Flash` — der Eigentümer hat am 2026-12-15 bestätigt, dass diese Modellwahl so beabsichtigt war; das ursprüngliche Goal genannte `Mistral Large 4` wurde deshalb nicht genutzt
- **Taskboard:** T-1062 bleibt upstream `in_progress`; diese Supervisor-Infrastrukturreparatur ist kein Board-Task

### Geänderte Dateien

- `crates/webagent-core/src/bench_events.rs` — panic-sicherer Hook mit Session → Bus → stderr, Payload/Ort/Backtrace, Kindprozess-Regressionen
- `crates/webagent-core/src/session_log.rs` — geprüfter Vier-Zustands-Persistenzvertrag und echte I/O-/Mutex-Fehlertests
- `crates/webagent-controller/src/controller/tests.rs` — bislang nicht registrierte Run-Status-Assertion als Test aktiviert
- `crates/webagent-webui/src/launcher.rs` — Clippy-konforme, semantisch neutrale Testkorrektur
- `docs/proofs/supervisor/panic-hook-failfast-diagnostics-20261213.md` — Incident-, Reparatur-, Review- und Gate-Beleg

### Verifikation

- `git diff --check`: grün
- `cargo fmt --all -- --check`: grün
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: grün
- `cargo check --locked --workspace --all-targets --no-default-features`: grün
- `cargo check --locked --workspace`: grün
- `cargo test --locked -p webagent-core bench_events --lib`: **13 passed, 0 failed**
- `cargo test --locked -p webagent-core session_log::tests::persistenzstatus --lib`: **2 passed, 0 failed**
- `cargo test --locked -p webagent-controller --lib`: **62 passed, 0 failed**
- `cargo test --locked -p webagent-webui --lib`: **73 passed, 0 failed**
- `cargo test --locked --lib`: **26 passed, 0 failed**
- `cargo test --locked -p webagent-core --lib -- --test-threads=1`: **682 passed, 1 failed**; ausschließlich der vorbestehende T-1059-Invariantenfehler für den historischen, tatsächlich verwendeten Branch `feat/T-1059-launcher-grok-bot`
- `cargo build --locked --release -p webagent -j 1`: grün, finaler Post-Review-Build **14m 50s**
- Gate-Protokolle: `C:\Users\lonov\AppData\Local\Temp\opencode\post-review-gates-summary.json` und zugehörige `post-review-*.log`; Release-Log: `C:\Users\lonov\AppData\Local\Temp\opencode\webagent-origin-fix-release-build-final.log`

### Review

- Separater Read-only-Reviewer: keine P0-, P1- oder P2-Funde
- Die vier ersten P3-Härtungspunkte wurden umgesetzt; der Abschluss-Review bestätigte zusätzlich die Aktualität von Release-Artefakt und Core-Testzahlen
- Der Reviewer änderte keine Datei, startete keinen `webagent.exe` und pushed nicht

### Lokales Release-Artefakt

- Pfad: `C:\Users\lonov\AppData\Local\Temp\opencode\webagent-rs-origin-fix-target\release\webagent.exe`
- Größe: `12,294,656` Bytes
- SHA-256: `712b5245326512617cff34f80b5f8ddfce0e3fd919b22077083118b87198e450`
- Das ist nur ein lokales Werkbank-Artefakt, kein Release und kein Deployment; das Crash-Forensik-Binary im kanonischen Worktree blieb unverändert

### Kontrollierter `teamleiter`-Smoke

- **Ergebnis:** bestanden; HTTP `200`, exakte Antwort `PONG teamleiter smoke ok`, `tools_used = []`, `delegations = []`
- **Lauf:** `C:\Users\lonov\AppData\Local\Temp\opencode\teamleiter-smoke-v2-20261214-172420`
- **Zeitfenster:** Request `2026-12-14T16:24:21.9166634Z` bis `2026-12-14T16:25:06.4901035Z`
- **Teamleiter:** primärer Orchestrator auf dem konfigurierten Brain `gemini`
- **Artefakte:** EXE unverändert, SHA-256 `712b5245326512617cff34f80b5f8ddfce0e3fd919b22077083118b87198e450`; erforderlicher x64-Loader `WebView2Loader.dll` aus `webview2-com-sys 0.33.0` wiederhergestellt, SHA-256 `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`; `RUST_BACKTRACE=1`
- **Antwort:** SHA-256 `6beaae726b6f4cba60cf177059955df239e112cc923a838513ac3364e8db47af`
- **Autoritativer Transkriptbeleg:** `teamleiter.chat.jsonl` von `172,674` Bytes / SHA-256 `624befeabbe95755b4d66a21f7b8bb87571b2147a70da155376768378fab2175` auf `172,892` Bytes / SHA-256 `ae88838d937776922ab6c57d49c5014769746e6a7b0d10d33a945b95196a6fd7`; neue User-/Agent-Einträge sind genau Request und PONG
- **Session-Beleg:** `20261214-172421-launcher-15748.log` (SHA-256 `dc25cdb2843538f2ee1c0efa4e5aa4eb75aeb7dbfbe3a125bd1a0e46e208f057`) und `.jsonl` (SHA-256 `38d19ca7d1ecdb3e7834ba1341832542c0a6a31085df3e7321dd09c880f4c110`) enthalten `launcher_agent_message` für `teamleiter`/`gemini`/`orchestrator`; keine Panic-/Backtrace-Marker
- **stderr:** 951 Bytes, SHA-256 `b84173233b43a24cc6b2726684669e83e9f0aa45e9e908df2a9bbf8576057d5a`; keine Panic-/Backtrace-Marker
- **Cleanup:** Launcher vor Cleanup aktiv; `taskkill /T /F` Exit `0`; 9 eindeutige Launcher-/WebView-PIDs erfasst; **0** Survivors; **0** Prozesse mit dem isolierten Release-EXE; unrelated API-Bridge PID `7056` erhalten
- **Maschinenlesbarer Abschlussbeleg:** `...\final-evidence.json`, SHA-256 `393b40c254d511cfc5063395241676f0283b2d23d3f74d10f1d661393597e495`
- **Unabhängige Abnahme:** separater Gemini-Managed-Review `20261214_191031_e91e2ed0`, Status `done`, 7 Zyklen, 4 Tool-Schritte, 0 Dateischreibvorgänge; eigener Read-only-Audit recomputete Hashes, Git-Objekte, Cleanup, Transkript und Prozesszustand. Verdikt: **`VERDICT: ACCEPTED`**
- **Review-Beleg:** Run-Meta `a2689cc0ac8ba0dac4a3a50e1074f7501d2b6aa0a7dfe8945bebb0bfe81979b9`; Run-Transcript `46cd97db28ce3ae21dc7d58fa1604a7b50af94bfab3e4550931c9cd7fd10c099`; Session-Log `dc0a74e81fdb770072addcf8cfa242875878b6bd04fc96c705674df2ea6222d6`; Quell-Evidenz `d57af4ea0a497b062c01fa5ba89d22f46c2a1089b06b25f5e25b83224fd42d98`; dauerhafte Review-Evidenz `docs/proofs/supervisor/smoke-review-evidence-20261214.json` / SHA-256 `9c5ea9458cf5d47cadd7c5a3b984af86f6bcfb4348ce9edc244f84a138719800`
- **Offener Produktbefund:** `handle_connection` liest den Socket nur einmal; ein separat segmentierter HTTP-Body wird als leerer JSON-Body behandelt. Der erfolgreiche Request nutzte deshalb einen kontrollierten Raw-Socket-Single-Write. Diese Produktlücke ist mit diesem Branch **nicht** behoben.

### Risiken und offene Blockaden

- Der primäre Panic vom 2026-12-13 bleibt unbekannt: Der alte Hook persistierte ihn nicht, und ein passender Dump liegt nicht vor
- Das ungeprüfte `SingletonLock`-Löschen im dirty Kanonik-Worktree bleibt ein plausibler, aber nicht bewiesener Mitverursacher; der saubere Reparaturbranch führt es nicht aus
- Zwei volle Core-Baseline-Fehler bleiben außerhalb des Runtime-Patches: die historische T-1059-Branch-Präfix-Invariante (`feat/` statt `feature/` in `docs/TASKBOARD.json`) und `timeouts::tests::test_env_multiplier`, der vom lokalen `brain_score`-p95-Cache abhängt. Beide sind vorbestehend; der fokussierte Runtime-Gate-Lauf ist davon unberührt und grün
- Der Runtime-Branch ist nicht in `master` integriert: Push, Merge, Tag, Release, Deployment und PR sind durch die Freigabe des Eigentümers vom 2026-12-15 **autorisiert**, aber bis zum bestandenen Review des finalen HEAD und einem grünen Gate-Lauf an diesem HEAD noch **nicht ausgeführt**. Das ist eine dokumentierte Lücke der Ship-Welle, kein erfundener Abschluss
- Der Versuch-6-Continuation ist noch nicht gestartet: die Bestätigungsprüfung des finalen HEAD ist mit Runde 7 (2026-12-16T15:07:00Z, `REJECTED`) und Runde 8 (2026-12-16T17:55:00Z, `REJECTED` — alle 15 Befunde `RESOLVED`, ein P3 zur Review-Statusaussage) durchgelaufen, Runde 9 steht aus; die Controller-/Plan-Abnahme und das Approval-Artefakt fehlen noch
- Der finale Dogfooding-SDLC ist weiterhin offen: Der saubere Worktree `feature/SDLC-DOGF-01-brain-json-size-limit` existiert auf Basis `6366324`, aber Versuch 5 endete vor Implementierung, Review und Abnahme. Die Upstream-Integration ist freigegeben (Eigentümer-Freigabe vom 2026-12-15), aber noch nicht ausgeführt
- Der aktuelle 12-Worker-Call-Budget erlaubte nach redundanter Discovery nur acht erfolgreiche Delegationen. Das unabhängige Audit empfiehlt eine enge Fortsetzung mit höchstens acht Calls statt einer globalen Budgeterhöhung
- Der Attempt-5-Preflight fand alle Session-Referenzen abwesend, während das Runtime-Log eine sofortige Teamleiter-Session-Wiederherstellung zeigt; die vollständige Provider-Session-Frische ist daher nicht für jeden Turn belegt
- Der bisherige Controller prüft nur die aktuelle HTTP-Antwort und ist als Abschlussgate ungeeignet: Eine echte Fortsetzung ergäbe einen False Negative, ein flacher Rollenaufruf einen False Positive. Der Continuation-Controller muss attempt-übergreifend semantisch prüfen
- Fehlgeschlagene Worker speichern ihren Provider-Resume-Kontext nicht; ein Retry beginnt ohne den verlorenen Thread
- Die Auswahlfrische des Brain-JSON-Kandidaten ist nicht belegt; er entspricht dem historischen Self-Research-Lauf `20261213-044159`
- Der offene Launcher-Befund (einmaliger Socket-Read statt vollständigem `Content-Length`-Body) ist durch den Raw-Socket-Single-Write nur im Smoke-Harness umgangen, nicht im Produkt behoben
- Ein Relay-Request über 66124 Zeichen wurde am 2026-12-16 erfolgreich abgeschickt (`sends=1`, `pasted_chars=66179` im `brain_score`-Event), aber es kam innerhalb des 420-Sekunden-Timeouts keine Antwort; der Relay lieferte die Vorantwort (`same_as_baseline=true`, `chars=9661` konstant). Die Ursache ist nicht bewiesen (möglich sind eine Längengrenze des Providers oder eine provider-seitige Verzögerung); die erneute Review-Anfrage wird deshalb als kompakte Nachricht gestellt. Der Code-Stand ist von diesem Vorfall nicht betroffen — die Stop-Knopf-Erkennung hat im selben Lauf `stop_seen=true` gemeldet
- Der isolierte Target-Ordner benötigt die x64-`WebView2Loader.dll` als Sidecar; nach dem Smoke liegt sie mit verifiziertem Hash neben der unveränderten EXE
- Der Smoke-Controller hing nach bereits erfolgreicher Antwort und abgeschlossenem Cleanup in seiner letzten JSON-Serialisierung; der Guardian und die direkte Prozessinspektion belegten 0 Survivors, danach wurde nur der bereits abgeschlossene Controller beendet
- Die Review-Abnahme belegt den aktuellen Hash- und Prozesszustand, ersetzt aber keine separat gespeicherten Pre-Smoke-Transkriptbytes und keinen vollständigen rohen HTTP-Wire-Capture; diese Grenzen bleiben ausdrücklich bestehen

---

## 2026-12-18 — SDLC-Lauf T-1063: Linux-Dogfooding (autonom)

**Arbeitsbaum:** `/root/webagent-rs-sdlc` (Worktree von `master` dee1c0d)
**Branch:** `feature/sdlc-linux-dogfooding`
**Commit:** `6fc1f6d` (Phase 0-3 abgeschlossen)
**Taskboard:** T-1063 claimed (owner: teamleiter)

### Phase 0 — Bestandsaufnahme und Arbeitsfähigkeit ✅
- Repo: Worktree auf `master` (dee1c0d), fremde uncommitte Änderungen im Haupt-Repo nicht angetastet
- WebKitGTK/GTK/libsoup + dev Pakete installiert
- Agenten-Konfiguration `~/webagent/data/agents/` komplett (7 Agenten)
- Bridge `:8788` läuft (HTTP 200, OpenRC `webagent-bridge`)
- agent_chat `:8765` läuft (WS, SQLite-Persistenz, PID 30412)
- `/tmp` auf 4G vergrößert (war bei 1.3G tmpfs voll → `ring` Build-Fehler)
- **Claim:** Task T-1063 im TASKBOARD.json geclaimt, Entscheidungsprotokoll erstellt

### Phase 1 — Design ✅
- `docs/LINUX_RUNBOOK.md` erstellt (Dienste, Start-Befehle, Beobachtung, Fehlerbilder, Known Issues)
- Bestand geprüft: `docs/DOGFOODING.md` existiert (Bridge-Protokoll, Windows-Ursprung)

### Phase 2 — Implementierung ✅
- `scripts/linux_dogfooding_check.py` erstellt (Verifikation Bridge + agent_chat + Binary)
- Beleg: `docs/proofs/sdlc-linux-dogfooding/verify_20261218-155601.json` (alle Checks grün)

### Phase 3 — Gates ✅
| Gate | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | gruen |
| `cargo check --no-default-features` | gruen |
| `cargo test -p webagent-core --lib` | 714 passed, 1 failed (T-1059 vorbestehend) |
| `cargo test -p webagent-transport --lib` | 297 passed, 0 failed |
| `cargo test -p webagent-webui --lib` | 84 passed, 0 failed |
| `cargo test -p webagent-benchmark --lib` | 200 passed, 0 failed |
| `cargo test -p webagent-controller --lib` | 62 passed, 0 failed |
| `cargo clippy -p webagent-core/transport/webui/benchmark/controller --all-targets -- -D warnings` | alle gruen |
| `cargo test -p webagent-api --lib` | Kompilierfehler (vorbestehend auf master) |
| `cargo test -p webagent-tui --lib` | 16 Fehler (vorbestehend auf master) |
| `cargo test -p webagent --lib` | Linker-Fehler: statische GTK/glib Dev-Pakete fehlen (Infrastruktur) |

### Phase 4 — Unabhängiges Review ⚠️
**Blockiert:** Reviewer muss eine externe Person sein (ich bin Implementierer, Selbstprüfung nicht zulässig per goal_aider.md §9).
Commit zum Review: `6fc1f6d` (Branch `feature/sdlc-linux-dogfooding`).

### Phase 5 — Doku + Board ⚠️
`docs/CURRENT_WORK.md` + `.json` aktualisiert (dieser Eintrag). TASKBOARD.json: T-1063 auf `claimed`.

### Phase 6 — Ship-Welle ⚠️
**Blockiert:** Push/Merge/Tag/Release erfordert GitHub-Credentials (nicht in dieser Umgebung). Freigabe durch Eigentümer erforderlich (goal_aider.md §4.2).

### Phase 7 — Unabhängige Abnahme ⚠️
**Blockiert:** acceptance_agent ist externe Person, nicht verfügbar.

### Phase 8 — Abschlussbericht ⚠️
In Vorbereitung.

### Known Issues (WebView-Launcher)
WebView-Binary crasht beim Start (SIGSEGV/GPF, musl-Linker-Problem). static-pie Binary läuft, hat aber kein webview-Feature. Launcher-Login/Chat nicht verfügbar. Workaround: CLI/Bridge + agent_chat.
