**Referenz.** Beleg der B2-Welle `fix/local-only-static-command-chain`; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# B2 — Local-only-Shell-Policy: statische Kommandoketten (2026-12-18)

Behebung des Blockers B2 aus dem Dogfooding-Versuch 6: die Local-only-Policy
verweigerte eine **statische** Repo-Inspektionskette als „Dynamischer
Kommandoaufruf“. Der Worker konnte den Repo-Zustand nicht inspizieren und
der Lauf endete nach 12 Runden ohne Textabschluss.

## Bindung

- Branch: `fix/local-only-static-command-chain`
- Basis: `57f1a89831250043bc248d6346117b45be0d4177` (master nach PR #237)
- Implementierungs-Commit (Runde 1): `51c47ef9d1eae17568e55372de65c3cea0d10ab3`
- Implementierungs-Commit (Runde-1-Schliessung): `bd1bf914d61c542f3785dda2d482581fd559b4b3`
- Implementierungs-Commit (Runde-2-Schliessung): `9c75ca3a65e2d9455ce78582c8c9a9a52eee82ec`
- Implementierungs-Commit (Runde-3-Schliessung): `9f75990c2c98cab09dc5210294be4c64596daca1`
- Finaler HEAD der Runde 3 (Doku-Commit): `792b036a22adaa14d2b7fd844f65e9a28f1275db`
- Finaler HEAD der Runde 4 (Doku-Commit, **geprueft und freigegeben**): `d2f0e821471882b232a874ca89653b137c0a5c5e`
- Merge-Commit nach `master`: `cb7f7343dcdeeb95b6bcdb21f443c2a47567f859` (Tree `58d0f32dc544abed0a61e364761ccbab799c8225`)
- Gate-Summary (finaler HEAD der Runde 4, `d2f0e821471882b232a874ca89653b137c0a5c5e`):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-final-round4\b2-gates.json` (SHA-256 `c6b8d9e87ef2d85bcfb8c7b046df4828d3b0f422c09a9502b7de5f8eb6e7d446`)
- Version: `0.12.32`
- Gate-Summary (Implementierungs-Commit Runde-3-Schliessung):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-9f75990\b2-gates.json`
  (SHA-256 `40ccd54c8deccd3d64fc27370c165c72548440cd6f01d44b51f5324ee267fb61`)
- Gate-Summary (finaler HEAD der Runde 3, `792b036a22adaa14d2b7fd844f65e9a28f1275db`):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-final-round3\b2-gates.json`
  (SHA-256 `496bccec3ed357187ca7ed0641acae0c0425962553ab2046cf0d82561d987ab2`)
- Gate-Summary (Implementierungs-Commit Runde-2-Schliessung):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-9c75ca3\b2-gates.json`
  (SHA-256 `2d9de373c15c96f8eadd717fc4c377472f27ed2b8917bb7e0a6d15f0eddbeaee`)
- Gate-Summary (Runde-1-Schliessung, Implementierungs-Commit `bd1bf91`):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-bd1bf91\b2-gates.json`
  (SHA-256 `c09830385ab082fff424dc629475f45d25ff654be336664a164decd0b35eb2e0`)
- Gate-Summary (Runde 1, Implementierungs-Commit `51c47ef`):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-51c47ef\b2-gates.json`
  (SHA-256 `5985f6755b92637543a102799cf869eb4a94bd292c988aa7180c69d73bcfa734`)
- Ausloeser-Beleg: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\attempt-6-outcome-20261217.md` §B2
  sowie `attempt-6-tight-continuation/stderr.log:61`
- Review-Runde-1-Rohantwort:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-review-raw-round1-20261218.txt`
- Review-Runde-2-Rohantwort:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-review-raw-round2-20261218.txt`
- Review-Runde-3-Rohantwort:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-review-raw-round3-20261218.txt`
- Review-Runde-4-Rohantwort:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-review-raw-round4-20261218.txt` (SHA-256 `6bc9e328682d14c485672fcde218b3aaab05f0af07c267be7986748a26050f0f`)
- Review-Artefakt Runde 4:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-review-confirmation-20261218.json` (SHA-256 `e8a68b60e07b49540c1fd073aa8655f4c5e6328ab893daa3bfe696ab6b23adaa`)
- Abnahme-Artefakt:
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-acceptance-20261218.json` (SHA-256 `532556f325c09a4cf7e473a0b699fc588d6c8221212509273bf6dd7789d88cf6`)
- RED-Beleg der Runde 3 (alter Code + neue Tests):
  `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-red-probe-round3.log`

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
| `local_only_group_suffix_denial` | neu: hinter einer fuehrenden Gruppe ist nur eine Property-Kette aus der festen Allowlist `SAFE_GROUP_PROPERTY_NAMES` (ohne Argumente) **oder** ein Vergleich mit einem einzelnen Literal erlaubt; Methodenaufrufe (`.Kill()`) und Indexer bleiben gesperrt |
| `local_only_group_comparison_denial` / `local_only_literal_operand` | neu (Review-Runde 2): der Vergleichsoperand muss ein **einzelnes** Literal sein — `$null`, ein vollstaendiger Single-Quoted-String, ein Double-Quoted-String ohne `$`/Backtick oder ein Wort ohne Leerzeichen |
| `contains_dynamic_command_substitution` (im Suffix-Pfad) | neu (Review-Runde 2): der Text hinter der Gruppe wird auf Command-Substitution geprueft; die Funktion erkennt `$(...)` auch **innerhalb** von Double-Quoted-Strings |
| `SAFE_GROUP_PROPERTY_NAMES` | neu (Review-Runde 2): feste Allowlist der Property-Namen — ein Property-Getter ist nicht generell codefrei (PowerShell kann eine `ScriptProperty` mit Scriptblock hinterlegen) |
| `LOCAL_ONLY_EXECUTABLE_CODE_LOADER_COMMANDS` / `local_only_executable_code_loader_denial` | neu (Review-Runde 2): `import-clixml` (samt der Alias-Formen `clixml` und `convertfrom-clixml`), `update-typedata` und `update-formatdata` sind gesperrt — sie laden **ausfuehrbaren Code aus einer Datei** (ScriptProperty-Getter oder Format-View-Scriptblock) und umgehen damit den Scriptblock-Guard |
| `deny_label_for_parenthesized_groups` | neu: die generische Denylist prueft Klammergruppen ebenfalls rekursiv |
| `local_only_inline_stage_is_unverifiable` | eine fuehrende Klammergruppe im Inline-Wrapper-Text wird ueber ihren **Inhalt** geprueft, nicht ueber das opake Klammer-Token |
| `split_posix_statements` (Escape-Semantik) | neu (Review-Runde 3, NEW_FINDING_1): ein Backtick escaptet das naechste Zeichen — auch innerhalb eines Double-Quoted-Strings (ein escaptes `"` beendet den String **nicht**); `''` ist innerhalb eines Single-Quoted-Strings ein escaptes Anfuehrungszeichen; auch ausserhalb von Strings escaptet ein Backtick das naechste Zeichen (`` `; `` ist ein literales Semikolon) |
| `map_quotes` | neu (Review-Runde 3): ein escaptes `"` ausserhalb von Strings oeffnet **keinen** String — sonst wuerde der Rest der Anweisung als Stringinhalt unsichtbar (Under-Detection) |
| `top_level_parenthesized_spans` / `match_parenthesized_chars` | neu (Review-Runde 3): Backtick-Escapes ausserhalb von Strings werden uebersprungen — Klammergruppen-Spanne und Anweisungszerlegung verwenden dieselbe String-Semantik |
| `deny_label_for_ampersand_parts` | neu (Review-Runde 3, Eigenbefund): ein **einzelnes** `&` ist in POSIX ein Statement-Trenner und in PowerShell der Aufrufoperator — die generische Denylist zerlegt die Anweisung zusaetzlich an `&` und prueft jeden Teil mit derselben Policy; die Zerlegung erfolgt zusaetzlich zu den Mustern ueber den Gesamtausdruck, damit musteruebergreifende Formen (z. B. die Fork-Bomb) unveraendert erkannt werden |

### Keine pauschale Tiefensperre

Die Rekursion prueft **jede** Ebene vollstaendig; es gibt keine Regel der Art
„alles mit `depth > 0` ist verboten“. Erst an der Rekursionsgrenze
(`MAX_WRAPPER_DEPTH = 3`, beim Erreichen der Grenze) wird fail-closed
gesperrt. Belegt durch die Regressionstests: drei Verschachtelungsebenen sind
erlaubt, eine verbotene Form bleibt auch tief unten verboten.

### Schmale Allowlist fuer fuehrende Gruppen

Eine fuehrende Klammergruppe ist ein **Wertausdruck**. Hinter ihr sind nur
zwei Formen erlaubt:

1. **Eine reine Property-Kette** — Property-Zugriffe **ohne Argumente** aus
   der festen Allowlist `SAFE_GROUP_PROPERTY_NAMES` (`.Lines`, `.Length`,
   `.Count`, `.FullName`, `.Name`, `.Id`, `.Year`, …).
2. **Ein Vergleich mit einem einzelnen Literal** — `(Get-Content x) -eq 'y'`,
   `(Get-Content x).Length -gt 0`, `(Get-Content x) -eq $null`.

Der **Name** der Property ist bewusst **begrenzt** (Review-Runde 2). Die
Begruendung aus Runde 1 („ein Property-Getter fuehrt keinen Code aus“) war
nicht tragfaehig: PowerShell kann auf einem Objekt eine `ScriptProperty` mit
einem Scriptblock hinterlegen, die beim Zugriff **ausgefuehrt** wird. Die
Allowlist enthaelt deshalb nur reine .NET-Properties der Typen, die die
erlaubten read-only Kommandos zurueckgeben (`String`/Auflistungen,
`Measure-Object`, `FileSystemInfo`, `Process`, `DateTime`, `MatchInfo`).

Die Kommandos, die **ausfuehrbaren Code aus einer Datei** in die Sitzung
laden koennen, sind zusaetzlich gesperrt: `import-clixml` (deserialisiert
`ScriptProperty`-Definitionen aus einer Datei) samt seiner Alias-Formen
`clixml` und `convertfrom-clixml`, `update-typedata` (`-TypeDataFile`) und
`update-formatdata` (`-FormattingData`, laedt einen Scriptblock in einen
Format-View, der beim Formatieren des Objekts ausgefuehrt wird). Alle
umgehen den Scriptblock-Guard, weil der ausfuehrbare Block nicht in der
Kommandozeile steht. `Add-Member` mit `ScriptProperty` bleibt durch den
Scriptblock-Guard gesperrt (die Klammern stehen in der Kommandozeile).

Gesperrt bleiben: Methodenaufrufe (`.Kill()`, `.ToString('o')`) — sie koennen
beliebigen Code ausfuehren —, Indexer (`[0]`), Variablen als Vergleichs-
Operand, Scriptbloecke, Klammern als Operand, jeder weitere Ausdruck und
jedes Kommando hinter der Gruppe.

Der Vergleich-Teil ist bewusst eng: erlaubt sind nur Operatoren, die zwei
Werte vergleichen und keinen Code ausfuehren koennen
(`-eq`, `-ne`, `-lt`, `-gt`, `-le`, `-ge`, `-like`, `-notlike`, `-match`,
`-notmatch`, `-contains`, `-notcontains`, `-in`, `-notin`, `-is`, `-isnot`),
und der Operand muss ein **einzelnes Literal** sein. `-replace` und `-split`
sind **nicht** erlaubt, weil sie einen Scriptblock akzeptieren koennten;
logische Operatoren (`-and`, `-or`, `-not`) sind **nicht** erlaubt, weil sie
keine Vergleiche sind.

Der Vergleich-Teil wurde in Review-Runde 1 ergaenzt: vorher war ein statischer
Vergleich (`(Get-Content x) -eq 'y'`) eine **falsche Ablehnung** — dieselbe
Defektklasse wie B2 selbst.

Die Operand-Regel wurde in Review-Runde 2 verschaerft: vorher genuegte ein
Text, aus dem die Zitat-Inhalte entfernt wurden. Dadurch blieb ein Vergleich
mit einer doppelt quotierten Command-Substitution erlaubt, die PowerShell zur
**Laufzeit** ausfuehrt. Erlaubt sind jetzt nur: `$null`, ein vollstaendiger
Single-Quoted-String (PowerShell interpoliert dort nichts), ein Double-Quoted-
String **ohne** `$` und ohne Backtick, oder ein Wort ohne Leerzeichen.
Zusaetzlich wird der gesamte Text hinter der Gruppe auf Command-Substitution
geprueft.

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
| `(echo ok; rm -rf /)` | Pflicht-Deny in einer mehrteiligen Klammergruppe (Review-Runde 1, FINDING_6) |
| `(echo ok; Remove-Item C:\data -Recurse -Force)` | Pflicht-Deny in einer mehrteiligen Klammergruppe (FINDING_6) |
| `(echo ok & rm -rf /)` | Pflicht-Deny in einer mehrteiligen Klammergruppe (FINDING_6) |
| `((Get-Content x))[0]` | Indexer auf einem Klammerausdruck |
| `(Get-Content x) -eq $env:SECRET` | Vergleich mit einer Variablen statt einem Literal |
| `(Get-Content x) -replace 'a','b'` | `-replace` akzeptiert einen Scriptblock |
| `(Get-Content x) -eq (Get-Content y)` | Klammer als Vergleichs-Operand |
| `(Get-Content x) -eq "$(Get-Process)"` | doppelt quotierte Command-Substitution — laeuft zur **Laufzeit** (Review-Runde 2, FINDING_3/FINDING_13) |
| `(Get-Content x) -eq "`id`"` | doppelt quotierter Backtick (Review-Runde 2, FINDING_3/FINDING_13) |
| `(Get-Content x) -eq "$env:SECRET"` | Interpolation in einem Double-Quoted-String (Review-Runde 2) |
| `(Get-Content x) -eq 'y' -replace 'a','b'` | zwei Tokens — kein einzelnes Literal (Review-Runde 2) |
| `(Get-Content x) -eq cmd /c evil` | Kommando-Operand — kein einzelnes Literal (Review-Runde 2) |
| `(Get-Content x).Foo` | Property ausserhalb der festen Allowlist (Review-Runde 2, FINDING_3) |
| `(Import-Clixml evil.xml).Length` | Deserialisierung laedt einen ausfuehrbaren Getter (Review-Runde 2, FINDING_3) |
| `clixml evil.xml` | Alias-Form von `Import-Clixml` — laedt denselben ausfuehrbaren Getter |
| `Update-TypeData -TypeDataFile evil.ps1xml` | Type-Data laedt einen ausfuehrbaren Getter (Review-Runde 2, FINDING_3) |
| `Update-FormatData -FormattingData evil.ps1xml` | Format-View laedt einen Scriptblock, der beim Formatieren ausgefuehrt wird |
| `(Get-Content x) -not 'a'` | logischer Operator ist kein Vergleich |
| `Write-Output "x`"; echo harmless"; rm -rf /` | Backtick-Quote-Evasion: das escapte `"` beendet den String nicht, das `rm -rf /` ist ein eigenes Statement (Review-Runde 3, NEW_FINDING_1) |
| `(Write-Output "x`"; echo harmless"; rm -rf /)` | dieselbe Form in einer Klammergruppe — die generische Denylist sah sie vorher als harmlose `echo`-Stage |
| `(echo `" ; rm -rf /)` | escaptes Anfuehrungszeichen ausserhalb von Strings oeffnet keinen String — das `;` trennt zwei Anweisungen |
| `echo ok & rm -rf /` | einzelnes `&`: POSIX-Statement-Trenner bzw. PowerShell-Aufrufoperator (Review-Runde 3, Eigenbefund) |
| `echo ok & Remove-Item C:\data -Recurse -Force` | dieselbe Klasse, Pflicht-Deny hinter einem `&` |

Zusaetzlich erlaubt (Review-Runde 1/2, Schliessung der falschen Deny):

| Form | Ergebnis |
|---|---|
| `(Get-Content x) -eq 'y'` | Allow — statischer Vergleich mit Literal |
| `(Get-Content x).Length -gt 0` | Allow — Property-Kette plus Vergleich |
| `(Get-Content x) -eq $null` | Allow — `$null` ist der einzige zulaessige Variable als Operand |
| `(Get-Content x).FullName` | Allow — Property aus der festen Allowlist |
| `(Get-Content x) -eq '$(Get-Process)'` | Allow — Single-Quoted-Strings werden in PowerShell nicht interpoliert |
| `(Get-Content x) -notin 'a'` | Allow — `-notin` wird wieder als eigener Operator erkannt (Review-Runde 2) |
| `echo ok 2>&1` | Allow — die `&`-Zerlegung darf keine Umleitung als Kommando missdeuten (Review-Runde 3) |
| `echo a && echo b` | Allow — verkettete, aber harmlose Kommandos |
| `echo 'a & b'`, `Write-Output "a & b"` | Allow — ein `&` **innerhalb** eines Strings ist ein Literal, kein Trenner |

Der Strict-Modus (`WEBAGENT_SHELL_STRICT=1`) sperrt die Kette weiterhin: Pipes
und Gruppierungen bleiben dort verboten. Die Lockerung gilt ausschliesslich
fuer den Local-only-Modus.

## Regressionstests

Sechs neue Tests in `crates/webagent-core/src/shell_policy.rs` (Review-Runde 1
hat drei weitere, Review-Runde 2 noch drei, Review-Runde 3 noch vier ergaenzt —
**sechzehn** insgesamt):

- `local_only_allows_static_parenthesized_value_expressions` (positiv, 10 Kommandos; enthaelt die exakte Attempt-6-Kette)
- `local_only_blocks_commands_hidden_in_parenthesized_groups` (negativ, 24 Kommandos)
- `local_only_unterscheidet_ni_von_new_object` (negativ + positiv)
- `denylist_sees_commands_inside_parenthesized_groups` (negativ, 4 Kommandos)
- `strict_mode_still_denies_parenthesized_chains` (negativ)
- `splitter_behalten_gruppen_zusammen` (Zerlegung **und** abschliessende Policy-Entscheidung)
- `denylist_zerlegt_mehrteilige_gruppeninhalte` (negativ; Review-Runde 1, FINDING_6)
- `pflicht_denys_bleiben_in_klammergruppen` (negativ; Review-Runde 1, FINDING_6)
- `gruppen_suffix_erlaubt_property_und_vergleich` (positiv **und** negativ; Review-Runde 1, FINDING_3)
- `vergleichs_operand_muss_ein_einzelnes_literal_sein` (positiv **und** negativ; Review-Runde 2, FINDING_3/FINDING_13)
- `property_zugriff_nur_aus_fester_allowlist` (positiv **und** negativ; Review-Runde 2, FINDING_3)
- `ausfuehrbarer_code_loader_ist_gesperrt` (negativ; Review-Runde 2, FINDING_3)
- `backtick_quote_evasion_ist_gesperrt` (negativ, 12 Kommandos in beiden Modi; Review-Runde 3, NEW_FINDING_1)
- `ampersand_trenner_ist_gesperrt` (negativ **und** positiv; Review-Runde 3, Eigenbefund `&`-Trenner)
- `split_posix_statements_respektiert_backtick_escapes` (Zerlegung; Review-Runde 3, NEW_FINDING_1)
- `split_posix_statements_respektiert_single_quote_escapes` (Zerlegung; Review-Runde 3)

## Review-Runde 1 (2026-12-18) — REJECTED

Das unabhaengige READ-ONLY-Review (Runde 1) hat die Welle am FINAL_HEAD
`66c2a7d495e9ac7ee46422a4f6759b45f28da82b` geprueft und **abgelehnt**:
2 P2, 2 P3, `DOC_TRUTHFULNESS: TRUE`, Reviewer-Konversation
`https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`.

| Befund | Schwere | Befund des Reviewers | Schliessung |
|---|---|---|---|
| FINDING_3 | P2 | `local_only_group_suffix_denial()` prueft keinen Property-Namen; die behauptete Allowlist (`.Lines`/`.Length`/`.Count`) sei nicht implementiert | **Code + Doku korrigiert (Stand Runde 1).** Die implementierte Regel war danach *dokumentiert*: eine reine Property-Kette (Property-Zugriff ohne Argumente, Name bewusst offen) **oder** ein Vergleich mit einem Literal. Der Vergleich-Teil wurde ergaenzt, weil ein statischer Vergleich vorher eine falsche Ablehnung war. Test: `gruppen_suffix_erlaubt_property_und_vergleich`. **Die Begruendung „ein Getter fuehrt keinen Code aus“ hat das Review in Runde 2 als nicht tragfaehig widerlegt — der Name ist seither an die feste Allowlist `SAFE_GROUP_PROPERTY_NAMES` gebunden (siehe Runde 2, FINDING_3)** |
| FINDING_6 | P2 | Die generische Denylist zerlegt mehrteilige Gruppeninhalte nicht erneut in Statements; `(echo ok; rm -rf /)` umgeht die Denylist | **Code korrigiert.** `deny_label_for_parenthesized_groups()` zerlegt den Gruppeninhalt jetzt mit `split_posix_statements()` in Anweisungen, bevor er geprueft wird. Nachgewiesen: `(echo ok; rm -rf /)`, `(echo ok; Remove-Item C:\data -Recurse -Force)`, `(echo ok & rm -rf /)` und `((echo ok); rm -rf /)` waren vorher **Allow** und sind jetzt **Deny** (in beiden Modi). Tests: `denylist_zerlegt_mehrteilige_gruppeninhalte`, `pflicht_denys_bleiben_in_klammergruppen` |
| FINDING_11 | P3 | `splitter_behalten_gruppen_zusammen()` prueft nur die Splitter-Hilfsfunktionen, keine abschliessende Allow-/Deny-Entscheidung | **Test ergaenzt.** Der Test prueft jetzt zusaetzlich `evaluate_with_modes()` fuer einen erlaubten Wertausdruck und fuer ein verstecktes Kommando |
| FINDING_15 | P3 | Der Belegtext behauptet eine engere Property-Allowlist als der Code; die Gate-Summary ist lokal nicht unabhaengig verifizierbar | **Belegtext korrigiert** (siehe oben). Der zweite Teil ist eine **Prozessnotiz ohne Code-Bezug**: die Gate-Artefakte liegen lokal und sind fuer den Reviewer grundsaetzlich nicht erreichbar — das ist in der Review-Nachricht auch so deklariert |

Der Reviewer hat nachweislich keine Datei geaendert (`FILES_CHANGED_BY_REVIEWER:
[]`), keine Builds, Tests oder Provider-Prozesse ausgefuehrt und **keinen**
P0-Befund gemeldet. Die Abnahme dieser Welle steht bis zu einem APPROVED aus.

## Review-Runde 2 (2026-12-18) — REJECTED

Das unabhaengige READ-ONLY-Review (Runde 2) hat die Welle am FINAL_HEAD
`1bfb7d9b0be163339c631dc9601d72554765be79` geprueft und **abgelehnt**:
0 P0 / 0 P1 / **2 P2** / 1 P3, `DOC_TRUTHFULNESS: TRUE`, Reviewer-Konversation
`https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`.

| Befund | Schwere | Befund des Reviewers | Schliessung |
|---|---|---|---|
| FINDING_3 | P2 | Die Begruendung „ein Property-Getter fuehrt keinen Code aus“ sei nicht tragfaehig (PowerShell kann eine `ScriptProperty` mit Scriptblock hinterlegen). Zusaetzlich: `local_only_group_comparison_denial` entferne per `quoted_spans_removed` auch Double-Quoted-Inhalte, bevor nach `$` gesucht werde — ein Vergleich mit einer doppelt quotierten Command-Substitution bleibe dadurch erlaubt; `local_only_stage_denial` kehre bei einer fuehrenden Gruppe frueh zurueck und erreiche die Substitutionspruefung nie | **Code korrigiert (zwei unabhaengige Ursachen).** (a) Der Property-Zugriff ist jetzt an die feste Allowlist `SAFE_GROUP_PROPERTY_NAMES` gebunden; die Kommandos, die ausfuehrbaren Code aus einer Datei laden koennen (`import-clixml` samt der Alias-Formen `clixml` und `convertfrom-clixml`, `update-typedata`, `update-formatdata`), sind gesperrt. (b) Der Vergleichsoperand muss ein **einzelnes Literal** sein (`local_only_literal_operand`): `$null`, ein vollstaendiger Single-Quoted-String, ein Double-Quoted-String ohne `$`/Backtick oder ein Wort ohne Leerzeichen; zusaetzlich wird der Text hinter der Gruppe mit `contains_dynamic_command_substitution()` geprueft, das `$(...)` auch **innerhalb** von Double-Quoted-Strings erkennt. Empirisch gemessen: die fuenf vom Reviewer genannten Formen waren vorher **Allow** und sind jetzt **Deny**. Tests: `property_zugriff_nur_aus_fester_allowlist`, `vergleichs_operand_muss_ein_einzelnes_literal_sein`, `ausfuehrbarer_code_loader_ist_gesperrt` |
| FINDING_13 | P2 | Die neu eingefuehrte Vergleichsfreigabe reisst dieselbe dynamische Substitutionsluecke in die Policy | **Code korrigiert** — siehe FINDING_3 (b). Die Vergleichsregel ist jetzt gegen dynamische Substitution abgesichert; zusaetzlich ist der logische Operator `-not` aus der Operatorliste entfernt und die Liste ist nach Laenge sortiert, damit `-notin` wieder korrekt erkannt wird |
| FINDING_15 | P3 | Widerspruechliche Abschlussaussagen im Belegpaket (nur Property-Kette zulaessig) und in `docs/CURRENT_WORK.md`; der Stand werde als „unreviewt“ bezeichnet, obwohl Runde 1 protokolliert ist; die Gate-Summary fuer FINAL_HEAD bleibe lokal nicht unabhaengig verifizierbar | **Belegtext und `docs/CURRENT_WORK.md` korrigiert** (siehe oben). Der letzte Teil bleibt eine **Prozessnotiz ohne Code-Bezug**: die Gate-Artefakte liegen lokal und sind fuer den Reviewer grundsaetzlich nicht erreichbar — das ist in der Review-Nachricht ausdruecklich deklariert |

Der Reviewer hat auch in Runde 2 nachweislich keine Datei geaendert
(`FILES_CHANGED_BY_REVIEWER: []`), keine Builds, Tests oder Provider-
Prozesse ausgefuehrt und **keinen** P0-Befund gemeldet. `FINDING_1`, `2`, `4`,
`5`, `6`, `7`, `8`, `9`, `10`, `11`, `12` und `14` wurden als **RESOLVED**
bewertet.

## Review-Runde 3 (2026-12-18) — REJECTED

Das unabhaengige READ-ONLY-Review (Runde 3) hat die Welle am FINAL_HEAD
`792b036a22adaa14d2b7fd844f65e9a28f1275db` geprueft und **abgelehnt**: 0 P0 / 0 P1 / **1 P2** / 1 P3,
`DOC_TRUTHFULNESS: TRUE`, Reviewer-Konversation
`https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`.

| Befund | Schwere | Befund des Reviewers | Schliessung |
|---|---|---|---|
| NEW_FINDING_1 | P2 | `split_posix_statements()` beruecksichtigt PowerShell-Backtick-Escapes innerhalb doppelt quotierter Strings nicht: `Write-Output "x`"; echo harmless"; rm -rf /` fuehrt in PowerShell `rm -rf /` aus, waehrend die Zerlegung den Rest als Stringinhalt behandelte — die generische Denylist sah die Form als harmlose `echo`-Stage | **Code korrigiert.** Die Zerlegung ist jetzt PowerShell-quote-bewusst: ein Backtick escaptet das naechste Zeichen auch innerhalb eines Double-Quoted-Strings (ein escaptes `"` beendet den String **nicht**), `''` ist innerhalb eines Single-Quoted-Strings ein escaptes Anfuehrungszeichen, und auch ausserhalb von Strings escaptet ein Backtick das naechste Zeichen. Konsistent dazu behandelt `map_quotes` Backtick-Escapes ausserhalb von Strings (kein String-Sprung durch ein escaptes `"`) und die Klammergruppen-Spanne ueberspringt sie ebenso. Empirisch gemessen (Sonde, vor dem Fix **Allow**, jetzt **Deny**): `(Write-Output "x`"; echo harmless"; rm -rf /)`, `(Write-Output "x`"; echo harmless"; Remove-Item C:\data -Recurse -Force)`, `(echo "x`"; harmless"; rm -rf ~)`, `(echo "x`"; harmless"; rm -rf *)`, `(echo "x`"; harmless"; format C: /q)`, `(echo `" ; rm -rf /)`, `echo `" ; rm -rf /`, `Write-Output "a``"; rm -rf /`, `Write-Output "x`"; echo harmless"& rm -rf /` — jeweils in **beiden** Modi. Tests: `backtick_quote_evasion_ist_gesperrt`, `split_posix_statements_respektiert_backtick_escapes`, `split_posix_statements_respektiert_single_quote_escapes` |
| FINDING_15 | P3 | Der Gate-Abschnitt am FINAL_HEAD sei nicht auf den vorgelegten finalen Gate-Lauf aktualisiert; er behauptet weiterhin, dieser Lauf werde erst nach dem Doku-Commit erstellt | **Belegtext, `docs/CURRENT_WORK.md` und `docs/CURRENT_WORK.json` korrigiert.** Der Gate-Abschnitt nennt jetzt die **tatsaechlich gelaufenen** Gate-Summaries mit SHA-256 — den Lauf am Implementierungs-Commit der Runde 3 und den Lauf am finalen HEAD der Runde 3 (`792b036`) als historischen Beleg. Fuer den **neuen** finalen HEAD gilt eine **strukturelle** statt einer zeitlichen Aussage (siehe unten, Abschnitt „Gates“) |

**Eigenbefund derselben Klasse** (im Review nicht genannt, von mir gefunden und
behoben): ein **einzelnes** `&` ist in POSIX ein Statement-Trenner und in
PowerShell der Aufrufoperator — beides fuehrt das folgende Kommando aus. Die
Stage-Pruefungen sahen nur die erste Stage der Kette, deshalb blieb
`echo ok & rm -rf /` von **beiden** Schichten (generische Denylist **und**
Local-only) erlaubt. Die Denylist zerlegt die Anweisung jetzt zusaetzlich an
`&` (`deny_label_for_ampersand_parts`) und prueft jeden Teil mit derselben
Policy. Die Zerlegung erfolgt **zusaetzlich** zu den Mustern ueber den
Gesamtausdruck, damit musteruebergreifende Formen (z. B. die Fork-Bomb
`:(){ :|:& };:`) und die Pflicht-Deny unangetastet erkannt werden. Test:
`ampersand_trenner_ist_gesperrt` (negativ **und** positiv — `echo ok 2>&1`,
`echo a && echo b`, `&` in Quotes bleiben erlaubt).

Der Reviewer hat nachweislich keine Datei geaendert
(`FILES_CHANGED_BY_REVIEWER: []`), keine Builds, Tests oder Provider-
Prozesse ausgefuehrt und **keinen** P0-Befund gemeldet. `FINDING_1`, `2`,
`3`, `4`, `5`, `7`, `8`, `9`, `10`, `11`, `12` und `14` wurden als **RESOLVED**
bewertet; `FINDING_6` und `FINDING_13` waren in Runde 3 **PARTIAL** und sind
mit dem Escape-Fix und dem `&`-Fix geschlossen.

## Gates

12/12 gruen am Implementierungs-Commit der Runde-3-Schliessung
`9f75990c2c98cab09dc5210294be4c64596daca1`
(HEAD vor und nach jedem Gate unveraendert, Status davor und danach clean):

| Gate | Ergebnis |
|---|---|
| `loader_repair` | Exit 0 (fail-closed Loader-Reparatur mit `-CargoTargetDir`) |
| `cargo_fmt_check` | Exit 0 |
| `core_shell_policy_tests` | **89 passed / 0 failed** |
| `focused_b2_shell_policy_tests` | **16 passed / 0 failed** |
| `core_tool_runner_tests` | **8 passed / 0 failed** |
| `core_worker_pool_tests` | **12 passed / 0 failed** |
| `core_clippy` | sauber (`-D warnings`) |
| `api_tests` | **224 passed / 0 failed** |
| `root_tests` | **26 passed / 0 failed** |
| `root_clippy` | sauber (`-D warnings`) |
| `api_clippy` | sauber (`-D warnings`) |
| `committed_diff_check` | Exit 0 |

Summary: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-impl-9f75990\b2-gates.json`,
SHA-256 `40ccd54c8deccd3d64fc27370c165c72548440cd6f01d44b51f5324ee267fb61`.

Zusaetzlich liegt der Lauf am finalen HEAD der Runde 3 (`792b036a22adaa14d2b7fd844f65e9a28f1275db`) vor:
`C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-gates-final-round3\b2-gates.json`, SHA-256 `496bccec3ed357187ca7ed0641acae0c0425962553ab2046cf0d82561d987ab2`, 12/12 gruen. Ein erster
Lauf an diesem HEAD hatte im Gate `core_tool_runner_tests` einen transienten
Umgebungsfehler (`bash_echo_ok`: „Shell nicht startbar.“, 7 passed / 1 failed);
er ist lokal als `b2-gates-final-round3-attempt1-transient-shell-start-failure`
erhalten, derselbe Test besteht isoliert und in allen anderen Laeufen, und der
eingefrorene Lauf ist der vollstaendige Wiederholungslauf am selben HEAD.

**Zum Lauf am finalen HEAD der Runde 4:** Der Gate-Lauf entstand **nach** dem
Commit, dessen Stand er prueft, und ist ueber das Review-Artefakt
(`b2-review-confirmation-20261218.json`, SHA-256
`e8a68b60e07b49540c1fd073aa8655f4c5e6328ab893daa3bfe696ab6b23adaa`) und das
Abnahme-Artefakt (`b2-acceptance-20261218.json`, SHA-256
`532556f325c09a4cf7e473a0b699fc588d6c8221212509273bf6dd7789d88cf6`) hash-pinned
gebunden. Die Review-Nachricht nannte beide Hashes (Implementierungs-Commit
und finaler HEAD). Die Gate-Artefakte liegen lokal und sind fuer den Reviewer
grundsaetzlich nicht erreichbar — das ist in der Review-Nachricht
ausdruecklich als **vorgelegter** Beleg deklariert.

Gate-Runner: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2_gate_runner.py`
(abgeleitet aus `feature_gate_runner.py`, gleiches fail-closed Protokoll: argv,
cwd, HEAD/Status vor und nach, Exit-Code, Logpfad, Log-SHA-256, semantische
Testzahlen; ein Gate mit null gelaufenen Tests gilt als Fehlschlag).

### Vorbestehende, nicht von dieser Welle verursachte Fehler

Die vollstaendige Core-Suite wurde zweimal gemessen, jeweils **an einem
Implementierungs-Commit dieser Welle**:

- Runde-2-Schliessung `9c75ca3`: **733 passed / 3 failed** im parallelen Lauf —
  `taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariante),
  `timeouts::tests::test_env_multiplier` (lokaler `brain_score`-p95-Cache) und
  `account_slots::tests::fill_missing_emails_from_order_labels_logged_in_slots`
  (flaky parallel, besteht seriell und isoliert);
- Runde-3-Schliessung `9f75990`: **744 passed / 2 failed** —
  `taskboard::tests::taskboard_invarianten_halten` (T-1059-Invariante) und
  `timeouts::tests::test_env_multiplier`; der `account_slots`-Test besteht in
  diesem Lauf.

Alle genannten Fehler sind vorbestehend und beruehren `shell_policy.rs` nicht.
Beleg zum zweiten Lauf: `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\b2-core-full-suite-impl-9f75990.log` (SHA-256 `bd8c3358a18a35267b47474e01c01fa0f3ccb52ec173f607a46c1909afdfb32e`).

Der Gate-Satz dieser Welle laeuft die Core-Suite nicht als Ganzes, sondern die
betroffenen Core-Teilmengen — genau wie in den vorherigen Wellen.

## Review-Runde 4 (2026-12-18) — APPROVED

Das unabhaengige READ-ONLY-Review (Runde 4) hat den Stand am FINAL_HEAD
`d2f0e821471882b232a874ca89653b137c0a5c5e` geprueft, gebunden an den Implementierungs-Commit `9f75990c2c98cab09dc5210294be4c64596daca1`, und
**freigegeben**: 0 P0 / 0 P1 / 0 P2 / 0 P3, `DOC_TRUTHFULNESS: TRUE`,
Reviewer-Konversation `https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`.

- `FINDING_1` bis `FINDING_16`: alle **RESOLVED**
- `OPEN_FINDINGS: none`, `NEW_FINDINGS: none`
- alle `REGRESSION_CHECKS: HOLDS`
- `FILES_CHANGED_BY_REVIEWER: []` — keine Datei geaendert, keine Builds, Tests
  oder Provider-Prozesse ausgefuehrt
- Review-Artefakt: `b2-review-confirmation-20261218.json`, SHA-256 `e8a68b60e07b49540c1fd073aa8655f4c5e6328ab893daa3bfe696ab6b23adaa`
- Rohantwort: `b2-review-raw-round4-20261218.txt`, SHA-256 `6bc9e328682d14c485672fcde218b3aaab05f0af07c267be7986748a26050f0f`
- Abnahme-Artefakt: `b2-acceptance-20261218.json`, SHA-256 `532556f325c09a4cf7e473a0b699fc588d6c8221212509273bf6dd7789d88cf6`

Der Reviewer hat ausdruecklich vermerkt, dass die Gate-Summaries und ihre
SHA-256-Werte **vorgelegte** Belege sind und er keine lokale Gate-Datei geoeffnet
und keine Hashes unabhaengig nachgerechnet hat.

## Veroeffentlichung (2026-12-18)

| Schritt | Beleg |
|---|---|
| PR | #238 (draft erstellt, dann auf ready gesetzt, dann gemerged) |
| Merge-Commit | `cb7f7343dcdeeb95b6bcdb21f443c2a47567f859` (Merge-Commit nach `master`; Tree-Gleichheit zum geprueften FINAL_HEAD `d2f0e821471882b232a874ca89653b137c0a5c5e` bestaetigt: `58d0f32dc544abed0a61e364761ccbab799c8225`) |
| Tag | `v0.12.32` (Tag-Objekt `d36ad8ba362d499b0c1473602a04cc091cf0d652`) |
| Release | Release-Workflow `50241082221` (success), Assets: Windows/Linux/Android + Loader |
| Evidence-Upload | 15 Beleg-Assets (Gate-Summaries, Review-Rohantworten 1–4, Review-Messages 2–4, Review- und Abnahme-Artefakt, Core-Suite-Log, Attempt-6-Beleg) |
| Deploy | aus dem Release-Asset in die Spielewiese, verifiziert (`DEPLOY_VERIFIED`, `all_checks_passed=true`, EXE-SHA-256 `add2c7b3647626788a35d70630a75e30db5436f180c730b4afefa8035d05221c`, `state.json`: `webagent 0.12.32 (cb7f7343d)`) |

**Der erste Deploy-Versuch schlug fehl und wurde automatisch zurueckgerollt:**
das Spielewiese-lokale `doctor.ps1` kannte die Version 0.12.32 nicht und ist bei
unbekannten Versionen bewusst fail-closed (`$expectedModelIds = $null` →
Check „Auth: Token → Modelle“ rot). Ursache war damit das **lokale
Ops-Skript**, nicht der Repo-Code (der Diff `57f1a898..d2f0e821` beruehrt die
Brain-/Modell-Registry nicht). Das Ops-Skript wurde um den Versions-Eintrag
`0.12.32` erweitert (Sicherung `doctor.ps1.bak-b2-20261218-080602`,
Parse-Gegenprobe gruen), danach lief der zweite Versuch durch.

### Gate-Lauf am finalen HEAD der Runde 4

12/12 gruen am FINAL_HEAD `d2f0e821471882b232a874ca89653b137c0a5c5e`:
`b2-gates-final-round4\b2-gates.json`, SHA-256 `c6b8d9e87ef2d85bcfb8c7b046df4828d3b0f422c09a9502b7de5f8eb6e7d446`.
Der Lauf entstand **nach** dem Commit, den er prueft, und ist ueber das
Review-Artefakt und das Abnahme-Artefakt hash-pinned gebunden.

### Doku-Policy-Gap

Die Publish-Fakten dieser Welle sind **erst nach dem Deploy** bekannt und
koennen deshalb nicht im selben Merge wie der Code stehen. Sie wurden deshalb
in einem **Doku-only-Commit nach dem Merge** `cb7f7343dcdeeb95b6bcdb21f443c2a47567f859` auf `master`
nachgetragen. Das ist ein Gap der Ship-Welle-Regel („Doku wird nicht
nachgereicht“) und wird in `docs/CURRENT_WORK.md` ausdruecklich als Gap
gefuehrt.

## Grenzen

- Local-only bleibt eine **Policy**, keine OS-Sandbox. Nicht statisch
  pruefbare Benutzer-Aliase, unbekannte Interpreter und zur Laufzeit gebildete
  Environment-Namen bleiben ausserhalb der statischen Analyse.
- Die Rekursion hat eine Tiefengrenze (`MAX_WRAPPER_DEPTH = 3`); an der Grenze
  wird fail-closed gesperrt, nicht erlaubt.
- Hinter einer fuehrenden Klammergruppe sind nur zwei Formen erlaubt: eine
  Property-Kette aus der festen Allowlist `SAFE_GROUP_PROPERTY_NAMES` (ohne
  Argumente) **oder** ein Vergleich mit einem einzelnen Literal. Mächtigere
  Ausdruecke (Methodenaufrufe, Indexer, berechnete Properties, Properties
  ausserhalb der Allowlist, Vergleichsoperanden mit mehr als einem Token)
  bleiben gesperrt.
- **B2 ist mit dieser Welle im Branch behoben und veroeffentlicht** (PR #238,
  Merge-Commit `cb7f7343dcdeeb95b6bcdb21f443c2a47567f859`, Tag `v0.12.32`,
  Release-Workflow `50241082221`, Deploy aus dem Release-Asset verifiziert).
  Das Review ist Runde 4 **APPROVED** (0 P0-P3); die Runden 1 bis 3 bleiben mit
  ihren tatsaechlichen REJECTED-Ergebnissen protokolliert.
- **Kein weiterer Attempt-6-Lauf.** Das Kontingent „genau ein Continuation“ ist
  verbraucht; ein weiterer Lauf braucht eine ausdrueckliche Eigentuemer-Freigabe
  **und** setzt einen neuen Controller, ein neues Review und eine neue
  Freigabe voraus.
- D-2 (WebView2-Freeze der NOACTIVATE-Kacheln, rund 20 % SSE-Fehlschlagquote
  in 5 Laeufen) ist **offen** und von dieser Welle nicht beruehrt. Die
  Fenstersichtbarkeit ist nicht die Ursache: geparkte Fenster werden fuer den
  Turn hereingeholt (`reveal_for_turn`), der gemessene Fehler war ein
  Renderer-Stall. Der Fix gehoert in eine eigene Welle (Transport/Relay).
