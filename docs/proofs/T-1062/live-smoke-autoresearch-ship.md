> **Referenz** — Abnahme-Run Teamleiter-Pipeline (autoresearch → Ship), geplant ab v0.12.29.

# Live-Smoke: ein Teamleiter-Turn bis GitHub-Release-Binary

## Voraussetzungen

- Launcher aus **Release**-Build (`target\release\webagent.exe launcher --no-open`)
- Agents unter `%LOCALAPPDATA%\webagent\data\agents\`: `teamlead` (orchestrator, primary, claude),
  `coder`, `reviewer`, `github_pfleger`, `dokumentator` mit Ship-Rollen (kein „nur Version lesen“)
- Brains eingeloggt; `gh` im PATH für `github_pfleger` (bash-Tool)
- Arbeitsbaum: sinnvoller Branch/PR-Stand; Version in root `Cargo.toml` = Release-Ziel

## Ablauf (ein POST)

Der Teamleiter prüft **jeden Schritt** (Freigabe oder Nachbesserung via erneutes `message_agent`):

1. `start_autoresearch_self` + `autoresearch_history` — Ideen-Abstimmung/Konsens, Top-1 gate
2. `message_agent` → **coder** — Umsetzung; bei mangelndem Beleg zurück an coder
3. `message_agent` → **reviewer** — `REVIEW_OK` oder Findings → ggf. zurück an coder
4. Nach REVIEW_OK: `message_agent` → **github_pfleger** und **dokumentator** (parallel)
5. Teamleiter-**Zusammenfassung** an den Nutzer (Top-1, Coder, Review, Tag/Asset, Docs)

## Beispiel-Request

Port aus Launcher-Log (`[launcher] bereit auf http://127.0.0.1:PORT/`).

```json
{
  "agent": "teamlead",
  "text": "Abschlussturn: autoresearch-self starten, auf Top-1 warten (wait_seconds 1800), dann volle Ship-Pipeline bis GitHub-Release-Binary. Coder setzt Top-1 minimal im Repo um (Tools). Reviewer nur REVIEW_OK mit Diff/Tests. Bei OK: github_pfleger mergt/taggt/pusht v* passend zu Cargo.toml und bestätigt webagent-windows-x86_64.exe auf GitHub Releases. Dokumentator aktualisiert docs/CURRENT_WORK.md und .json sowie diesen Proof mit SHA/Tag. Am Ende Zusammenfassung mit Release-URL."
}
```

```powershell
$base = "http://127.0.0.1:PORT"
[System.IO.File]::WriteAllText("$env:TEMP\wa-ship-turn.json", '<JSON oben UTF-8>')
curl.exe -s -S -X POST "$base/api/agents/message" `
  -H "Content-Type: application/json" `
  --data-binary "@$env:TEMP\wa-ship-turn.json" `
  --max-time 7200 -o "$env:TEMP\wa-ship-turn-out.json"
Get-Content "$env:TEMP\wa-ship-turn-out.json" -Raw
```

`--max-time 7200`: autoresearch + mehrere Worker können >30 min dauern (Launcher-Socket hat kein 30s-Limit).

## DoD (Abnahme)

| Stufe | Beleg |
|--------|--------|
| Autoresearch | `tools_used` enthält `start_autoresearch_self` + `autoresearch_history`; Wiki Top-1 in Delegation an Coder |
| Coder | `delegations[]` coder mit Diff-/Tool-Beleg |
| Reviewer | `REVIEW_OK` oder begründete Findings |
| GitHub | Tag `v*` + Release-Asset-URL/SHA in `github_pfleger`-Reply |
| Docs | `dokumentator`-Reply nennt CURRENT_WORK + Proof |
| Session | Worker behalten Provider-Thread (`*.session.json` stabil) |

## Logs

`%LOCALAPPDATA%\webagent\data\logs\sessions\*-launcher-*.log` — `launcher_agent_message`, Relay, `[relay] post-send`.