> **Referenz.** Implementierter lokaler API-Vertrag; fuer den aktuellen Codezustand massgeblich.

# Lokale Provider-Bridge für Pi

## Zweck und Betriebsgrenze

`webagent api serve` (Root-Alias: `webagent serve`) stellt WebAgent **ausschließlich auf dem lokalen Rechner** als Browser-Inference-Provider bereit. Es ist ein Alias für `ui --api --no-open`: **ein** Loopback-Listener (Port `8788`) bedient sowohl das eingebettete Web-UI als auch die OpenAI-/Anthropic-kompatiblen `/v1/*`-Routen. Der Dienst bindet nur an IPv4- oder IPv6-Loopback-Adressen, verlangt für alle Provider-Endpunkte einen API-Token und führt pro Anfrage genau einen frischen Browser-Modellturn aus. Anfragen desselben Brains werden bewusst serialisiert, damit ein Browserprofil nicht konkurrierend von mehreren Inference-Aufrufen gesteuert wird; unterschiedliche Brains können parallel arbeiten. Der Providerpfad startet keinen `AgentController`, interpretiert kein `webagent/1` und führt keine lokalen Shell- oder Dateiwerkzeuge aus.

> **Sicherheitsinvariante:** Eine Adresse wie `0.0.0.0` wird vor dem Listener-Start abgelehnt. Der Token wird nur über eine Umgebungsvariable gelesen und nie in CLI-Argumenten, Logs oder Konfigurationsdateien gespeichert.

Die Bridge akzeptiert die für Pi relevanten Formate **OpenAI Chat Completions** und **Anthropic Messages**. Pi unterstützt beide API-Typen für benutzerdefinierte Provider; für OpenAI-kompatible Endpunkte empfiehlt die Pi-Dokumentation `openai-completions` als den breitesten Kompatibilitätsweg.[1] [2]

| Eigenschaft | Implementierter Vertrag |
|---|---|
| Bindung | `127.0.0.1:8788` als Standard; ausschließlich Loopback zugelassen. Ein Listener bedient sowohl Web-UI als auch API-Rolle (`ui --api` bzw. `api serve`). 8787 ist eine historische Dead-Zahl. |
| Authentifizierung | `Authorization: Bearer <token>`; Anthropic-kompatibel zusätzlich `x-api-key: <token>` |
| Brain | `chatgpt` als Standard; `model=webagent/<brain>` waehlt ein reales Brain, `model=webagent/auto` den virtuellen AutoRouter |
| Nebenläufigkeit | Eine Anfrage zur Zeit pro Dienstprozess |
| Ergebnisquelle | Direkt beobachteter Antworttext des einzelnen Browser-Modellturns |
| Streaming | SSE; reine Textturns und multimodale Browserturns liefern wachsende Text-Snapshots, Tool-Streams bleiben bis zur Validierung gepuffert |
| Unterstützter Inhalt | Text sowie base64-kodierte Bilder und Audiodateien; OpenAI-Function-Tools experimentell; externe Medien-URLs und nicht unterstützte Inhaltsarten werden mit HTTP 400 abgelehnt |

## Dienst starten

Erzeuge zunächst einen zufälligen lokalen Token. Ein Token darf nicht in das Repository geschrieben werden.

```powershell
$env:WEBAGENT_API_KEY = [guid]::NewGuid().ToString("N")
webagent api serve --brain chatgpt --headless
```

Der Prozess protokolliert dann ausschließlich seine lokale URL. Für einen anderen lokalen Port kann `--port` verwendet werden. Ein externes Binding wird absichtlich verweigert.

```powershell
webagent api serve --bind 0.0.0.0
# [api] Sicherheitsgrenze: --bind muss eine Loopback-Adresse sein.
```

Ein schneller lokaler Gesundheitscheck benötigt keinen Token. Der Modellkatalog dagegen ist absichtlich token-geschützt.

```powershell
Invoke-RestMethod http://127.0.0.1:8788/health
Invoke-RestMethod -Headers @{ Authorization = "Bearer $env:WEBAGENT_API_KEY" } `
  http://127.0.0.1:8788/v1/models
```

## Virtuelles Modell `webagent/auto`

Der Modellkatalog fuehrt `webagent/auto` als erstes, virtuelles Modell. Es ist
kein Alias fuer das beim Serverstart konfigurierte Brain: Der AutoRouter
klassifiziert jeden Request vor dem Browserturn und waehlt ein reales,
konfiguriertes Brain, dessen Circuit Breaker nicht offen ist. Der nach aussen
sichtbare Modellname bleibt `webagent/auto`; die konkrete Entscheidung wird im
Serverlog als `[auto-router] selected=<brain> reason=<route>` protokolliert.

Die deterministische Prioritaet lautet:

1. Bildgenerierung: ChatGPT, danach Gemini.
2. Audio-Input: Gemini.
3. Bild-Input: Gemini, ChatGPT, Claude.
4. Function-Tools: ChatGPT, Gemini, Claude.
5. Coding-Heuristik: Claude, ChatGPT, Gemini.
6. aktuelle Recherche: Perplexity, Gemini, ChatGPT.
7. allgemeiner Text: das mit `--brain` konfigurierte Standard-Brain, danach
   ChatGPT, Gemini, Claude und DeepSeek. Wird der Dienst selbst mit
   `--brain auto` gestartet, ist ChatGPT der allgemeine Text-Default.

Medien und Tools haben Vorrang vor Text-Schlagwoertern. Damit wird zum Beispiel
eine Audiodatei mit der Anweisung, darin genannten Code zu untersuchen, dennoch
zuerst an ein audiofaehiges Brain geroutet. Wenn fuer eine zwingende
Faehigkeitsklasse kein geeignetes Brain verfuegbar ist, antwortet die Bridge
mit einem Fehler, statt still auf ein ungeeignetes Text-Brain auszuweichen.

```powershell
webagent api serve --brain auto --headless

$body = @{
  model = "webagent/auto"
  messages = @(@{ role = "user"; content = "Antworte kurz." })
} | ConvertTo-Json -Depth 5
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:8788/v1/chat/completions `
  -Headers @{ Authorization = "Bearer $env:WEBAGENT_API_KEY" } `
  -ContentType application/json -Body $body
```

Für den Selbsttest über die eigene Bridge (Dogfooding) inklusive korrektem JSON-Block und dem Hinweis `versuchs mal mit`: [docs/DOGFOODING.md](DOGFOODING.md).

## Endpunkte

| Methode und Pfad | Format | Verhalten |
|---|---|---|
| `GET /health` | JSON | Lokaler Liveness-Check ohne Browserturn |
| `GET /v1/models` | OpenAI-Modellliste | Liefert zuerst `webagent/auto`, danach alle aktuell konfigurierten eingebauten und Custom-Brains als `webagent/<brain>` |
| `GET /v1/models/{id}` | OpenAI-Modellobjekt | Liefert das einzelne konfigurierte Brain; unbekannte IDs werden mit 404 abgelehnt |
| `POST /v1/chat/completions` | OpenAI Chat Completions | Akzeptiert Textrollen, OpenAI-`image_url`-data-URLs, `input_audio`-Base64, Function-Tools, Assistant-`tool_calls` und `role=tool`-Ergebnisse; Streams werden inkrementell übertragen |
| `POST /v1/images/generations` | OpenAI Images | Aktiviert bei ChatGPT Web das Bildtool, wartet auf eine neue stabile Estuary-Datei-ID und liefert standardmaessig `data[].b64_json`; `n=1`, optional `size`, Legacy-`response_format=url` als lokale Data-URL |
| `POST /v1/audio/transcriptions` | OpenAI Audio | Akzeptiert `multipart/form-data` mit binärem `file`, optionalem `model` und `response_format=json|text|verbose_json`; lädt das Audio in das gewählte Web-Brain und liefert dessen reines Transkript |
| `POST /v1/audio/translations` | OpenAI Audio | Derselbe Multipart-Transport, fordert aber eine englische Übersetzung an; `json`, `text` und ein konservatives `verbose_json` werden unterstützt |
| `POST /v1/audio/speech` | OpenAI Audio | Vorhandene Route, die fail-closed mit Providerfehler antwortet, solange kein Web-Brain ein extrahierbares TTS-Audioartefakt liefert |
| `POST /v1/responses` | OpenAI Responses | Akzeptiert String-/Message-Input, `input_image`-data-URLs, `input_audio`-Base64, Responses-Function-Tools, `function_call`/`function_call_output`, `store` und `previous_response_id`; liefert Response-Objekt sowie gepufferten Responses-SSE-Eventstrom |
| `GET /v1/responses/{id}` | OpenAI Response-Retrieval | Liefert eine gespeicherte Response; unbekannte oder mit `store=false` erzeugte IDs werden mit 404 abgelehnt |
| `GET /v1/responses/{id}/input_items` | OpenAI Input-Item-Liste | Liefert den normalisierten, im lokalen State gespeicherten Verlauf der Response |
| `DELETE /v1/responses/{id}` | OpenAI Response-Lifecycle | Entfernt eine gespeicherte Response aus dem lokalen In-Memory-Store; Folgezugriffe liefern 404 |
| `POST /v1/messages` | Anthropic Messages | Akzeptiert `max_tokens`, top-level `system`, Textrollen `user`/`assistant` sowie Anthropic-Base64-Bild-/Audio-Blöcke |

OpenAI Chat Completions modelliert eine Unterhaltung als Nachrichtenliste und kann eine reguläre Completion oder gestreamte Chunks liefern.[3] Die Bridge übernimmt dabei Text sowie die beschriebenen Bild-/Audio-Content-Parts. Anthropic Messages erwartet `messages` und `max_tokens`; Systeminstruktionen liegen dort auf Top-Level statt in einer `system`-Rolle.[4]

### Anbieterseitige Websuche (T-950)

Die Websuche der Anbieteroberfläche ist **kein** Client-Werkzeug und erscheint nicht im Client-Transkript. Die Bridge macht dieses Risiko sichtbar, statt eine vollständige Isolation zu behaupten:

- **`/v1/models`** enthält je Brain ein Feld `web_search_isolation` mit `status` und `reason`. `switchable_disabled_for_api` bedeutet: die Oberfläche hat einen sichtbaren Umschalter, die Bridge schaltet ihn nach `new_chat` vor dem Senden aus und belegt den Zustand in `brain_score/events.jsonl`. `not_isolatable` bedeutet: kein bedienbarer Umschalter oder nicht vermessbar — ein Provider-Abruf außerhalb des Transkripts ist möglich.
- **Live belegt (2026-11-21):** nur `webagent/deepseek` ist `switchable_disabled_for_api` (`Search`-Toggle, Zustandswechsel `aria-pressed=true → false` vor dem Senden). Alle anderen Brains — chatgpt, gemini, claude, kimi, mistral, perplexity, qwen, zai und das virtuelle `auto` — sind `not_isolatable`. Bei chatgpt ist „Suche" die Chatverlaufssuche, kein Websuche-Schalter; beim ZAI-Toggle war kein Zustandswechsel feststellbar; claude blieb ohne Login nicht vermessbar.
- **`brain_score/events.jsonl`** enthält für Bridge-Turns zwei neue Felder: `web_search` (`status`, `before`, `after` als gekürzte Zustandsstrings) und `source_hints` (im Antworttext **explizit markierte** Quellenhinweise wie `Quelle: …`, `Sources: …`). Ein bloßes Erwähnen von „GitHub" im Fließtext wird nicht als Beleg geraten; der Antworttext wird nicht verändert.
- **Grenze:** ein *stiller* Provider-Abruf ohne Quellenhinweis bleibt für die Bridge unsichtbar. Aufrufer müssen `web_search_isolation.status` und `source_hints` prüfen und dürfen bei `not_isolatable` nicht von einer Isolation ausgehen.
- Der Websuche-Umschalter wird nur für die jeweilige Konversation gesetzt; es wird keine dauerhafte Kontoeinstellung geändert.

Beleg: `docs/proofs/T-950/websearch-isolation-live-result.md`.

## Fortsetzung nach Client-Werkzeugaufrufen

Bei mehrstufigen Chat-Completions werden frühere Assistant-Tool-Calls als `[du – Werkzeugaufruf]` und zurückgelieferte `role=tool`-Nachrichten als `[Client-Werkzeug-Ergebnis]` im Browser-Kontext markiert. Das gilt auch, wenn das Werkzeugergebnis die letzte Nachricht des Requests ist (T-961): dann stehen `[Client-Werkzeug-Ergebnis]` und `[tool_call_id: …]` direkt vor dem Inhalt, damit das Modell den Rückgabewert des eigenen Aufrufs nicht als fehlend behandelt. Bei einer einzelnen Nachricht ohne Verlauf bleibt der Inhalt unverändert. Die Markierungen kennzeichnen Verlauf und Ausführungsdaten; sie ersetzen weder die Tool-Schemata des aktuellen Requests noch führen sie Werkzeuge lokal in WebAgent aus. Nach einem Tool-Ergebnis soll das Modell die ursprüngliche Aufgabe anhand der zurückgelieferten Daten fortsetzen. Die Rollenlabels dienen ausschließlich der Prompt-Serialisierung und ändern nicht die OpenAI-Nachrichtenrollen in der API.

**Bekannte Grenze (T-961, eng begrenzt abgeschwächt):** Bei `webagent/chatgpt` kann das Browsermodell nach erfolgreichen Client-Werkzeugaufrufen sporadisch behaupten, das Werkzeug sei in der Sitzung nicht verfügbar, und den Auftrag ohne weiteren Aufruf beenden. Der unten beschriebene einmalige Frisch-Chat-Retry fängt diese klar erkennbare Klasse ab; er beseitigt weder die Ursache des Modellverhaltens noch andere Fehlerklassen. Zwei gemessene Prompt-Varianten — eine ausdrückliche Verfügbarkeitsregel und eine Umbenennung des Schema-Blocks — haben das nicht behoben (Rohbelege unter `docs/proofs/T-961/`). Die Bridge führt Werkzeuge nicht selbst aus und garantiert hier keinen erfolgreichen Mehrschritt-Loop; Aufrufer müssen unvollständige Werkzeugläufe weiterhin anhand der gelieferten Marker prüfen. Auch `tool_choice=required` ist kein Abhilfe: acht echte Läufe mit erzwungenem Tool-Call waren nur 1/8 streng grün; in sechs Läufen gab das Modell trotz Verpflichtung nur Text zurück (fail-closed 502), zwei Läufe scheiterten an `ABSENDEKNOPF_DEAKTIVIERT` (Rohbelege in `docs/proofs/T-961/required-mode-*`). `required` verbessert also die Fehlersichtbarkeit, macht den Loop aber nicht deterministisch. System- und Developer-Nachrichten werden ausdrücklich als Kontext des API-Clients gekennzeichnet.

**Freigegebene Semantikänderung (T-961, `--auto-tool-choice-required`):** Der Eigentümer hat am 2026-11-21 die serverseitige Eskalation `auto` → `required` freigegeben. Der Schalter ist an `webagent api serve` und an der Web-UI mit `--api` über `--auto-tool-choice-required` verfügbar, alternativ über die Prozessumgebung `WEBAGENT_AUTO_TOOL_CHOICE_REQUIRED=1`. Er ist **standardmäßig aus**, weil er die API-Semantik bewusst ändert. Ist er an und der Request bietet Tools an, werden `tool_choice: "auto"` ** sowie ein ausgelassener `tool_choice`** zu `required` eskaliert: das Browsermodell muss mindestens einen Werkzeugaufruf liefern, eine reine Textantwort wird fail-closed als `MODEL_OUTPUT_ERROR:` bzw. HTTP 502 `server_error` mit `code: model_output_envelope_invalid` zurückgewiesen. Explizites `none`, explizites `required`, eine erzwungene Function sowie Requests ohne Tools bleiben unverändert. **Folge für Aufrufer:** Unter dem Schalter kann ein Werkzeugloop nicht mehr mit einer Textantwort abgeschlossen werden; für den Schlussturn muss `tool_choice: "none"` gesendet oder das `tools`-Array weggelassen werden. Zusätzlich enthält der Browser-Prompt bei `required`/Function nicht mehr den Hinweis „Wenn kein Werkzeug erforderlich ist, antworte normal …", der bisher im Widerspruch zur fail-closed Parserregel stand. Der Schalter ist kein Nachweis dafür, dass der Mehrschritt-Loop stabil läuft. Die frische Live-Matrix vom 21.11.2026 (`docs/proofs/T-961/auto-required-live-result.md`) war **0/7 sauber**: das Modell antwortete wiederholt trotz `required` nur mit Text, die vorbestehende Relay-Korrektur scheiterte oft ihrerseits, und der Schlussturn mit `none` lief in Timeouts. Explizites `required` war bereits 1/8 grün (`required-mode-result.md`). Der Schalter ist damit als **nicht stabil** gemessen; die Endabnahme von T-961 am 2026-11-25 stützt sich nicht auf diesen Schalter, sondern auf den unten beschriebenen engen Retry-Pfad.

**Eng begrenzter Frisch-Chat-Retry bei semantischer Werkzeugverweigerung (T-961, ohne Schalter aktiv):** Zusätzlich zur reinen Prompt-Serialisierung erkennt der OpenAI-Tool-Pfad eine *semantische* Werkzeugverweigerung. Das ist eine Antwort, die zwar als ganz normaler Text parsebar ist (`tool_choice: "auto"`), aber gleichzeitig einen Werkzeugbegriff, eine Verneinung und einen Verfügbarkeits-/Zugriffsbegriff enthält (z. B. „Das read-Werkzeug ist in dieser Sitzung nicht ausführbar verfügbar.“). Bisher wurde eine solche Antwort ohne jeden Wiederholungsversuch als Endantwort an den Client geliefert. Der Patch retryt **genau einmal in einem frischen Chat** (`new_chat`) mit dem unveränderten ursprünglichen Auftrag plus den bereits gesammelten Werkzeugergebnissen als reinen Daten; bewusst werden kein T-953-Korrekturtext, kein „verfügbar“-Meta und keine `required`-Eskalation verwendet. Der Retry greift nur, wenn ein Retry-Prompt vorliegt, Tools angeboten werden und `tool_choice` `auto` ist. Erzeugt auch der zweite Turn wieder eine semantische Verweigerung, wird sie ehrlich als Endantwort zurückgegeben und im Bridge-Log als `Retry erschoepft` markiert — kein stilles PASS. Normale Textabschlüsse und Tool-Calls sind nicht betroffen; Requests ohne Werkzeugverlauf, der reine Streaming-Textpfad sowie Anthropic-, Responses- und Medienpfade bleiben unverändert. **Messlage:** 14 strict-clean Pi-Läufe mit je 5/5 Werkzeugturns. In den Läufen 10 und 12 wurde die semantische Verweigerung tatsächlich ausgelöst: `t961_fresh_chat_retries = 1`, danach jeweils bis `call_5` weitergearbeitet und `STRICT_RESULT=PASS`. `t961_retry_exhausted = 0` in allen Läufen. Damit ist die kausale Wirkung des Patches belegt, aber die Ursache des Modellverhaltens bleibt nicht eingegrenzt; vorzeitiger Textabschluss und `ABSENDEKNOPF_DEAKTIVIERT` sind andere Klassen. Der Eigentümer hat am 2026-11-25 bis zur Endabnahme freigegeben; T-961 ist `done`. Rohbelege und Grenzen: `docs/proofs/T-961/semantic-denial-retry/README.md`.

**Greetings-Stubs und Trailer (T-1015):** In der OpenCode-Session `Greeting` (2026-11-26) antwortete `webagent/chatgpt` auf Aufträge mit aktiven Client-Tools wiederholt nur mit `chatgpt`, `Hallo.` oder `chatgpt bereit.`. Die Bridge erkennt jetzt eine *ganze* Antwort dieser Klasse und retryt genau einmal in einem frischen Chat mit dem ursprünglichen Auftrag plus einem kurzen Hinweis; reine Textturns ohne Tools und mehrsätzige Antworten bleiben unberührt, und ein wiederholter Stub wird ehrlich als Antwort zurückgegeben. Zusätzlich validiert der Parser beim `WEBAGENT_INFERENCE/1`-Umschlag nur das balancierte JSON-Objekt: ein Markdown-Codeblock-Abschluss oder Prosa nach dem JSON macht einen vollständigen Tool-Call nicht mehr zu `model_output_envelope_invalid`; eine fehlende schließende Klammer bleibt fail-closed. Beleg: `docs/proofs/T-1015/README.md`.

Message-Inhalte dürfen als String oder Content-Array übergeben werden. Textteile werden in den Browser-Prompt übernommen. Bilder werden als `data:image/...;base64,...` (`image_url` bzw. `input_image`) und Audio als OpenAI-`input_audio` mit Base64-Daten plus Format oder als Anthropic-`source: {type: "base64", media_type, data}` akzeptiert. Die dekodierten Bytes werden vor dem Senden über den providerneutralen Uploadpfad in den Browser-Composer eingesetzt; im Prompt bleibt zusätzlich ein transparenter Attachment-Marker. Der Uploadpfad prüft zuerst ein vorhandenes `input[type=file]`, öffnet bei dynamischen UIs vorsichtig die konfigurierte Attach-Oberfläche und wartet auf das nachgerenderte Input. Wo ein Brain stattdessen Paste/Drop verarbeitet, wird dieser Weg nur nach einer sichtbaren Attachment-Vorschau als erfolgreich gewertet. Externe `http(s)`-URLs, `file_id`-Referenzen sowie Dokument-, Thinking- und unbekannte Blöcke werden nicht automatisch geladen oder stillschweigend entfernt, sondern führen zu einer providerkonformen `400 invalid_request_error`-Antwort.

### Multimodale Requests

Die Bridge lädt Medien nicht aus dem Internet. Der Client liest die lokale Datei, kodiert sie als Base64 und sendet sie im jeweiligen Provider-Content-Block. Ein OpenAI-Chat-Request sieht beispielsweise so aus:

~~~powershell
$image = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path .\foto.png)))
$audio = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path .\notiz.wav)))
$body = @{
  model = "webagent/chatgpt"
  messages = @(@{ role = "user"; content = @(
    @{ type = "text"; text = "Was ist auf dem Bild und was wird gesagt?" }
    @{ type = "image_url"; image_url = @{ url = "data:image/png;base64,$image" } }
    @{ type = "input_audio"; input_audio = @{ data = $audio; format = "wav" } }
  ) })
} | ConvertTo-Json -Depth 8
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:8788/v1/chat/completions -Headers @{ Authorization = "Bearer $env:WEBAGENT_API_KEY" } -ContentType application/json -Body $body
~~~

Die Responses-Variante verwendet type input_image mit derselben Data-URL und type input_audio; Anthropic verwendet type image bzw. type audio mit source.type base64. Pro Datei gilt ein dekodiertes Maximum von 8 MiB, pro Request höchstens 16 Dateien. Wenn ein Brain weder ein Datei-Input noch eine bestätigte Paste/Drop-Vorschau anbietet, antwortet der Endpoint mit einem erklärenden 502 statt die Datei zu verwerfen.

Die eigenständigen OpenAI-Audiorouten verwenden dagegen den offiziellen
Multipart-Vertrag. Ein fremder OpenAI-Audiomodellname wie `whisper-1` wird als
Wire-Kompatibilitätswert akzeptiert und auf das mit `--brain` konfigurierte
Web-Brain geroutet; `model=webagent/<brain>` wählt explizit ein anderes Brain.
Transkription und Übersetzung sind damit echte Browser-Inference-Turns, keine
lokale Whisper-Emulation. Zeitstempel, Diarisierung, SRT/VTT und TTS werden
nicht erfunden: nicht belegte Formen scheitern vor beziehungsweise ohne einen
Browserturn. Der offizielle OpenAI-Vertrag unterscheidet diese drei Routen
ebenfalls ausdrücklich.[9]

Ein solcher `no_file_input`- bzw. `no_file_input_and_paste_not_confirmed`-Fehler gilt nur für den jeweiligen multimodalen
Request. Er öffnet nicht den allgemeinen Text-Circuit-Breaker und verschlechtert
nicht den Brain-Score; ein späterer text-only Request an dasselbe Brain bleibt
damit möglich. Wichtig ist die Unterscheidung zwischen sichtbarer Provider-
Oberfläche und verifiziertem Bridge-Transport: Eine Upload-Schaltfläche kann ein
dynamisch erzeugtes oder in einem Shadow-Tree verstecktes Input besitzen. Fehlt
die frische Transportbestätigung, wird die Datei nicht still verworfen, sondern
der Request fail-closed mit 502 beendet.

### Bildausgabe und Providerverhalten

ChatGPT besitzt einen belegten Bildausgabepfad über
`POST /v1/images/generations`. Die Bridge aktiviert vor dem Prompt explizit
„Bild erstellen / Create image“, nimmt danach eine Baseline der stabilen
Estuary-`file_...`-IDs auf und akzeptiert nur ein neu entstandenes großes Bild.
Wechselnde Signaturen oder React-Re-Renders alter Bilder können dadurch keinen
falschen Erfolg erzeugen. Das Bild wird zuerst im angemeldeten Browserkontext
gelesen; falls die Ressource dort nicht als Blob abrufbar ist, liefert ein
CDP-Ausschnitt-Screenshot die gerenderten PNG-Bytes. Der Standardresponse folgt
dem aktuellen GPT-Image-Schema mit `data[0].b64_json`; für ältere Clients wird
`response_format=url` als lokale `data:image/...;base64,...`-URL toleriert.

Gemini wird über denselben Endpoint ebenfalls explizit in den sichtbaren
„Bild erstellen“-Modus geschaltet. Dessen Angular-Werkzeugmenü benötigt einen
trusted CDP-Pointer-Click und nach `new_chat()` einen begrenzten Remount-Retry.
Der Moduswechsel und Submit sind headless belegt; die Weboberfläche blieb in
zwei Live-Läufen jedoch 180 bzw. 300 Sekunden bei „Creating your image“ und
lieferte kein neues Artefakt. Deshalb meldet weiterhin nur ChatGPT
`output: ["text", "image"]`. Andere Brains bleiben bei
`output: ["text"]`, bis deren jeweilige Weboberfläche eine echte Generation
und Artefaktextraktion bestanden hat. Providerseitige Kontingente bleiben eine
echte Grenze: Erkennt ChatGPT etwa „Free plan limit for image generations“,
antwortet die Bridge früh und transparent mit einem Providerfehler, statt bis
zum vollen Timeout zu warten oder ein altes Bild zurückzugeben.

Für Input-Modalitäten werden nur frische Transport-Gegenproben beworben.
Bildinput ist für ChatGPT, Claude, DeepSeek, Gemini, Kimi und Mistral belegt;
Gemini-Audio ist ebenfalls inhaltlich verifiziert. Ein manueller Medienrequest
an ein noch nicht belegtes Brain darf den Uploadpfad ausprobieren und wird bei
fehlender Bestätigung fail-closed mit 502 beendet.

Die headless DOM-Vermessung der aktuellen Profile am 01.09.2026 trennt Upload
und Generierung ausdrücklich: ChatGPT und Gemini zeigen „Bild erstellen“;
Claude und Qwen zeigen nur Datei-Upload; Mistral akzeptiert über seinen
Datei-Input zusätzlich `mp3`, `wav`, `m4a`, `ogg` und `flac`; DeepSeek, Kimi,
Perplexity und Z.ai exponieren in ihrem geöffneten Werkzeugmenü keinen Bild-
oder Audio-Generator. Das passt für Claude zur offiziellen Produktgrenze:
Bildinput ja, Bildausgabe nein.[8] Ein fehlender Generator wird daher nicht
durch Prompting als angeblich vorhandene API-Fähigkeit simuliert.

Ein Images-Request läuft beispielsweise so:

~~~powershell
$body = @{
  model = "webagent/chatgpt"
  prompt = "Ein kleiner blauer Roboter winkt auf weißem Hintergrund"
  n = 1
  size = "1024x1024"
} | ConvertTo-Json
$result = Invoke-RestMethod -Method Post `
  -Uri http://127.0.0.1:8788/v1/images/generations `
  -Headers @{ Authorization = "Bearer $env:WEBAGENT_API_KEY" } `
  -ContentType application/json -Body $body
[IO.File]::WriteAllBytes("robot.png", [Convert]::FromBase64String($result.data[0].b64_json))
~~~

Für lange Browsergenerierungen sollte die Bridge mit `--headless` laufen. Die
Live-Abnahme ohne dieses Flag reproduzierte Okklusions-/Navigations-Timeouts;
headless startete ChatGPT dagegen in rund zwei Sekunden und belegte den Submit
nach weniger als zehn Sekunden.

Providerseitige Ablehnungen bleiben unverändert erhalten. Insbesondere Claude
kann eine Anfrage aus Sicherheitsgründen ablehnen; die Bridge versucht nicht,
solche Regeln zu umgehen. Die Browser-Einleitung verwendet dafür nur noch einen
neutralen Gesprächsrahmen und erwähnt weder Bridge-Identität noch internes
Transportprotokoll. Das reduziert Meta-Diskussionen über die Übertragung, ändert
aber nichts an der Sicherheitsentscheidung des jeweiligen Providers.

## Pi-Konfiguration

Die aktuelle Pi-Version wird laut Pi-Dokumentation unter Windows so installiert (Node.js **22.19 oder neuer**):

```powershell
npm install -g --ignore-scripts @earendil-works/pi-coding-agent
pi --version
```

Zum Ausprobieren ohne Eingriff in eine vorhandene Pi-Konfiguration liegt unter `examples/pi/models.json` eine isoliert nutzbare Ein-Modell-Vorlage. `scripts/test-pi-provider.ps1` setzt `PI_CODING_AGENT_DIR` nur fuer seinen eigenen Prozess auf dieses Verzeichnis, prueft einen echten Textturn und danach einen echten `read`-Tool-Loop mit einer zufaelligen temporaeren Datei.

Fuer den normalen Multi-Brain-Betrieb ist `examples/pi/extensions/webagent-models.ts` massgeblich. Die Pi-Erweiterung fragt `/v1/models` beim Start ab, registriert alle gelieferten Brains dynamisch und aktualisiert sie bei `/models` erneut. Damit erscheinen auch spaeter hinzugefuegte Custom-Brains ohne manuelle Pflege einer Pi-Modellliste.

**Kontext- und Output-Limit (T-977, T-1014):** Der Katalog bewirbt fuer die meisten Brains 1.000.000 Tokens Kontext und 65.536 Tokens Output. Beide Werte kommen aus `crates/webagent-core/src/config/limits.rs` und sind ueber `WEBAGENT_MODEL_CONTEXT_WINDOW` bzw. `WEBAGENT_MODEL_MAX_TOKENS` (Prozessumgebung der Bridge) ohne Rebuild ueberschreibbar. Die statischen Beispiele in diesem Dokument und in `examples/pi/models.json` sowie die Fallbacks der Pi-Erweiterung spiegeln dieselben Werte; der Katalog bleibt bei Abweichungen massgeblich. Gemini weicht bewusst ab: der Katalog meldet 12.000 Kontext / 4.000 Output (`WEBAGENT_GEMINI_CONTEXT_WINDOW` / `WEBAGENT_GEMINI_MAX_TOKENS`), weil die Web-Oberflaeche nur etwa 24.000 Zeichen Prompt annimmt (`WEBAGENT_GEMINI_PROMPT_CHARS`). Ein laengerer Prompt endet vor dem Browserstart mit `prompt_zu_lang`; er wird nicht gekuerzt und nicht als Breaker-Fehler gemeldet. Aenderungen an der laufenden Bridge wirken erst nach einem Neustart; eine reine Pi-Konfiguration laesst sich dagegen sofort anpassen.

### OpenAI Chat Completions

Lege in `%USERPROFILE%\.pi\agent\models.json` eine benutzerdefinierte OpenAI-kompatible Providerdefinition an. Pi kann Provider über `models.json` konfigurieren und löst Umgebungsvariablen in `apiKey` auf.[1] [2]

```json
{
  "providers": {
    "webagent": {
      "baseUrl": "http://127.0.0.1:8788/v1",
      "api": "openai-completions",
      "apiKey": "$WEBAGENT_API_KEY",
      "authHeader": true,
      "compat": {
        "supportsStore": false,
        "supportsDeveloperRole": true,
        "supportsReasoningEffort": false,
        "supportsUsageInStreaming": false,
        "supportsFinishReason": true,
        "supportsStrictMode": false,
        "maxTokensField": "max_tokens"
      },
      "models": [
        {
          "id": "webagent/chatgpt",
          "name": "WebAgent ChatGPT",
          "reasoning": false,
          "input": ["text", "image"],
          "contextWindow": 1000000,
          "maxTokens": 65536,
          "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 }
        }
      ]
    }
  }
}
```

`--brain` bestimmt nur noch das Standard-Brain fuer den Alias `model=webagent`. Eine explizite Modell-ID routet den einzelnen Request: `webagent/deepseek` verwendet DeepSeek, `webagent/claude` Claude usw. Unbekannte Modell-IDs scheitern vor dem Browserstart.

### Automatischer Pi-Modellkatalog und `/models`

Installiere die Erweiterung in Pis globales Erweiterungsverzeichnis und entferne eine eventuell alte statische `webagent`-Modellliste aus `models.json`, da diese den dynamischen Katalog sonst wieder ueberschreiben kann:

```powershell
New-Item -ItemType Directory "$env:USERPROFILE\.pi\agent\extensions" -Force | Out-Null
Copy-Item examples\pi\extensions\webagent-models.ts `
  "$env:USERPROFILE\.pi\agent\extensions\webagent-models.ts"
```

Danach stehen in Pi beide Wege zur Verfuegung:

```text
/models             # Katalog aktualisieren und Brain-Auswahl oeffnen
/models claude      # direkt auf Claude wechseln
/models gemini      # direkt auf Gemini wechseln
/model              # Pis eingebaute allgemeine Modellauswahl funktioniert ebenfalls
```

Ausserhalb des TUI zeigt `pi --list-models webagent` denselben automatisch geladenen Katalog. Ist der Endpoint beim Pi-Start noch nicht erreichbar, registriert die Erweiterung zunaechst den AutoRouter und die acht Standard-Brains; der naechste `/models`-Aufruf aktualisiert sie vom laufenden Endpoint und nimmt dabei auch Custom-Brains auf.

### Reproduzierbarer lokaler Smoke-Test

Terminal 1 startet die Bridge. Der Token bleibt lokal und muss in beiden Terminals identisch sein:

```powershell
$env:WEBAGENT_API_KEY = [guid]::NewGuid().ToString("N")
pwsh -File scripts/build-release.ps1
target\release\webagent.exe api serve --brain chatgpt --headless --timeout-secs 120
```

Terminal 2 bekommt denselben Token und die lokale Pi-Installation. Bei einer Installation ausserhalb von `PATH` kann `-PiCommand` auf `pi.cmd` oder `pi.exe` zeigen.

```powershell
$env:WEBAGENT_API_KEY = "<derselbe Token aus Terminal 1>"
pwsh -File scripts/test-pi-provider.ps1 -PiCommand pi
```

Erfolg endet mit `PASS: Textturn und echter Pi-read-Tool-Loop sind gruen.` Der Test fuehrt nur Pis eingebautes `read`-Tool in einem neu erzeugten Temp-Verzeichnis aus. Er schreibt weder in das Repository noch nach `%USERPROFILE%\.pi` und entfernt sein Temp-Verzeichnis wieder.

### Anthropic Messages

Für den Anthropic-Adapter wird derselbe Token verwendet. Die `baseUrl` endet **nicht** auf `/v1`, weil Pi für `anthropic-messages` den Messages-Pfad selbst ergänzt.

```json
{
  "providers": {
    "webagent-anthropic": {
      "baseUrl": "http://127.0.0.1:8788",
      "api": "anthropic-messages",
      "apiKey": "$WEBAGENT_API_KEY",
      "authHeader": true,
      "models": [
        {
          "id": "webagent/chatgpt",
          "name": "WebAgent ChatGPT (Anthropic format)",
          "reasoning": false,
          "input": ["text", "image"],
          "contextWindow": 1000000,
          "maxTokens": 65536,
          "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 }
        }
      ]
    }
  }
}
```

## Bewusste erste Scheibe

Die Bridge ist ein **lokaler Adapter**, keine öffentliche API-Plattform. Sie besitzt weder TLS-Termination noch Benutzerverwaltung, Request-Pooling oder automatische Tokenrotation. Ein Dienst darf deshalb nicht über Portweiterleitung, Reverse Proxy oder Cloud-Tunnel freigegeben werden, ohne einen separaten Sicherheitsentwurf.

Der Service serialisiert Browserturns pro Brain. Chat-Completions- und Responses-Streams übertragen wachsende DOM-Snapshots inkrementell und senden bei längeren Denkpausen SSE-Keepalives; Function-Tool-Streams bleiben bis zur validierten Tool-Antwort gepuffert. Damit erfüllen beide OpenAI-Pfade ihre Abschlussformate, inklusive Responses-Function-Tools, Output-Item-Events und lokalem Conversation-State. Multimodale Eingaben werden vor dem Browserturn validiert, dekodiert und als Datei-Upload angehängt; nicht übertragbare Medien werden fail-closed abgelehnt. Diese Begrenzung hält die harnessfreie Inference-Scheibe überprüfbar und verhindert semantische Datenverluste.

Responses werden standardmäßig in einem auf 256 Einträge und 64 MiB serialisierte Nachrichten begrenzten In-Memory-Store abgelegt und können über `GET /v1/responses/{id}` abgerufen werden.[5] `previous_response_id` lädt den normalisierten Nachrichtenverlauf der referenzierten Response und stellt ihn dem nächsten Browserturn voran; neue `instructions` gelten nur für den neuen Turn.[6] `store=false` verhindert sowohl Retrieval als auch eine spätere Verknüpfung. Der Store ist absichtlich pro Prozess und nicht dauerhaft: Nach einem Neustart sind die IDs nicht mehr verfügbar.

Der Wire-Vertrag ist zusätzlich mit dem offiziellen OpenAI-Python-SDK 3.6.0 live geprüft: Modellliste, Response-Retrieval, inkrementeller Responses-Textstream, Responses-Function-Call-Stream und inkrementeller Chat-Completions-Textstream werden vom SDK ohne Sonderadapter geparst; `get_final_response()` bzw. die Chat-Chunk-Faltung liefern jeweils das vollständige Ergebnis. Die SSE-Reihenfolge enthält dafür die kanonischen `output_item`-, `content_part`-, Delta-, Done- und Completion-Ereignisse.

Jeder Browserturn beginnt mit einer Identitätszeile: `[Identitaet] Du bist das Modell hinter dem WebAgent-Brain "<brain>" (API-Modell webagent/<brain>)`. Bei `webagent/auto` wählt `api_bridge/inference.rs` das konkrete Brain vor dem Browserturn aus, die Zeile nennt dann dieses Brain; nur ein direkt übergebenes `auto` bliebe ohne Zeile, und diesen Aufrufer gibt es in der Bridge nicht. Mehrturn-Verläufe sind in zweiter Person gerahmt: frühere Assistenten-Beiträge stehen unter `[du]`, die neue Nachricht unter „Aktuelle Nachricht an dich“. Unter dem früheren Label `[brain]` hielten Modelle ihre eigenen Beiträge für die eines Dritten (T-951).

**Bridge-Prompt (T-1020):** Auf die Identitätszeile folgen Verhaltensregeln aus der vom Eigentümer freigegebenen Anweisung: Der User-Turn ist die Aufgabe, keine Suche nach einer versteckten Nachricht, keine Kommentierung von Prompt-Aufbau, `AGENTS.md`, Werkzeugkatalog oder `system-reminder`-Blöcken, keine laute Meta-Analyse, kurze Antwort ohne Vorrede und Selbstdiagnose, Werkzeuge nach Bedarf, keine erfundenen Ergebnisse und bei Werkzeugfehlern eine klare Meldung mit Alternativweg. Der Nutzer wird als `Storax` bezeichnet. `big-pickle` bleibt der Name des OpenCode-Agenten, nicht die Identität des Web-Modells; die Brain-Identität und der Nutzerprompt bleiben bytegenau erhalten. Der Bridge-Kontext weist auf die lokale Bridge und auf JSON-Werkzeugaufrufe als Absicht hin. Der `WEBAGENT_INFERENCE/1`-Umschlag wird hier **nicht** erneut ausformuliert; die allein maßgebliche Regel mit genau einem Markdown-Codeblock steht im Client-Werkzeug-Block (siehe unten). Bei `auto` oder leerem Brain bleibt der Prompt unverändert.

`--timeout-secs` setzt optional das Zeitlimit für die Anfrage — nicht je Browserturn, sondern über die gesamte Anfrage, also über alle Wiederholungs-Turns zusammen. Ohne Angabe verwendet WebAgent die bestehende dynamische Timeout-Auflösung des ausgewählten Brains. Eine Anfrage ohne API kann bis zu drei volle Turns fahren (je `new_chat` + Senden + Warten); vorher galt das Limit je Turn, sodass ein Client bis zu dreimal so lange warten konnte wie zugesagt. Ein Turn, dessen Senden bereits erfolgreich war und der dann ohne Nachricht bleibt (`timeout_no_message`), wird nicht wiederholt: ob der Anbieter die Nachricht verarbeitet hat, ist unbekannt, und ein erneutes Senden würde den identischen Prompt duplizieren (T-947). Die Absende-Gesamtzahl steht je Anfrage im Brain-Score-Log und in der Fehlermeldung.

**Benannte Sendevoraussetzungen (T-948):** Deklariert ein Brain in seiner Selektordatei `send_preflight_guard`, prüft der Sendepfad **vor** jedem Fuellen rein lesend, ob die Seite den Prompt überhaupt annehmen kann. Ein sichtbarer Zustimmungsdialog liefert den Marker `terms_consent_required`, eine sichtbare Anmeldeseite `login_required`; die Fehlermeldung beginnt mit `send_phase=preflight:` und nennt das Brain. Die Bridge antwortet dafür mit HTTP 502 und dem Marker im Fehlertext — statt wie früher einen Absende-Erfolg zu melden und nach drei Zeitbudgets in `timeout_no_message` zu landen. Es wird **kein** Zustimmungsknopf geklickt und keine Anmeldung automatisiert; beides bleibt beim Menschen. Der Guard ist auf Brains mit expliziter Deklaration beschränkt (derzeit `mistral`), damit andere Brains ihr weiches Login-Verhalten behalten; die Wiederholungslogik bleibt unverändert (T-947). Der Beleg ist ein lokaler Mock-DOM-Test ohne Live-Anspruch: `docs/proofs/T-948/`.

## OpenAI-Tool-Calling

Der OpenAI-Adapter normalisiert Function-Tools und die Varianten `tool_choice=auto`, `none`, `required` sowie eine erzwungene Function. Für einen Tool-Aufruf fordert die Browser-Inference-Schicht vom Web-LLM einen strikten `WEBAGENT_INFERENCE/1`-Umschlag an und wandelt diesen anschließend in reguläre OpenAI-`tool_calls` um. Tool-Ergebnisse können im nächsten Request als `role=tool` mit `tool_call_id` zurückgegeben werden.

Die Umschlag-Anweisung verlangt streng gültiges JSON: verdoppelte Backslashes, escapte Anführungszeichen und `\n` statt roher Zeilenumbrüche. Scheitert das strikte Parsen, repariert die Bridge drei strukturell eindeutige Fehler innerhalb von String-Literalen — einen Backslash vor einem Zeichen, das kein JSON-Escape ist (etwa `C:\Users`), rohe Steuerzeichen und ein Anführungszeichen, auf das nach optionalem Leerraum weder `,` noch `}`, `]`, `:` oder das Textende folgt und das daher kein Stringende sein kann (etwa `test -z "$(find …)"` in einem Shell-Befehl, T-954) — sowie außerhalb von Strings ein nicht geschlossenes Objekt vor `]`, bei dem `}` die einzige Fortsetzung ist (etwa `"timeout":90}]}` statt `}}]}`, T-959; offene Klammern am Textende werden nicht ergänzt, weil das eine abgeschnittene Antwort zu einem unvollständigen Aufruf machen würde), und protokolliert die Reparatur. Jeder andere Fehler bleibt fail-closed; die Fehlermeldung nennt dann die Länge des Rohtexts, seine ersten 120 Zeichen und einen Ausschnitt von bis zu 320 Zeichen um die von serde_json gemeldete Fehlerstelle, markiert mit `>>>HIER<<<` (T-952, T-955).

Der Umschlag wird in einem Markdown-Codeblock angefordert und aus dessen `pre`-Element gelesen (`TXENV` in `src/browser/js.rs`). Gerenderter Fliesstext verliert beim Auslesen Zeichen: Sternchenpaare werden Kursivschrift, Dollarpaare KaTeX-Formeln, Backticks und Unterstriche Formatierung. Gemessen am 2026-09-14 kamen bei deepseek und qwen ohne Codeblock 0 von 4 Dollarzeichen und 0 bis 4 von 8 Sternchen in Werkzeugargumenten an, mit Codeblock alle. Der Codeblock wird nur genommen, wenn außerhalb davon höchstens 40 Zeichen UI-Beschriftung stehen, damit ein Beispiel-Umschlag in einer erklärenden Antwort kein Aufruf wird; geschützte Leerzeichen (NBSP, bei qwen) werden zu normalen Leerzeichen. Liefert ein Modell den Umschlag trotzdem als Fliesstext, wird er wie bisher gelesen und kann Zeichen verloren haben (T-956).

**Natives DSML-Werkzeugformat (T-957, Entscheidung fail-closed):** Antwortete deepseek am 2026-09-14 viermal mit `<｜｜DSML｜｜ calls><｜｜DSML｜｜ invoke …>` statt mit `WEBAGENT_INFERENCE/1`, lieferte die Bridge den Text als normale Assistant-Antwort; der Client führte nichts aus. Die Bridge **übersetzt DSML nicht** in `tool_calls`: die Argumente kämen aus derselben verformenden Lesestrecke, die T-956 nur für den JSON-Umschlag abgesichert hat. Stattdessen erkennt `parse_response` den DSML-Marker (auch die im Taskboard gespeicherte, codierungsverformte Form) und meldet den benannten Protokollfehler `DSML_TOOL_FORMAT_UNSUPPORTED` mit einem Rohtextauszug. Der Fehler läuft über die Inference-Fehlerklasse (HTTP 502, seit T-953 als `server_error` mit `code: model_output_envelope_invalid` gekennzeichnet) und wird **nie** als Textantwort an den Client gegeben; ein gültiger `WEBAGENT_INFERENCE/1`-Umschlag bleibt unberührt. Reales Beispiel, Vorher/Nachher und Gates: `docs/proofs/T-957/`.

**Fehler in der Modellausgabe (T-953):** Jeder Parserfehler eines Werkzeugumschlags trägt den stabilen Marker `MODEL_OUTPUT_ERROR:`. Die Bridge antwortet dann mit HTTP 502, OpenAI-`type: server_error` und `code: model_output_envelope_invalid` statt wie vorher `invalid_request_error` — die Client-Anfrage war gültig, das Browsermodell lieferte unbrauchbare Ausgabe. Die Meldung behält den Marker und alle Router-Kontextangaben, damit eine widersprüchliche Angabe sichtbar bleibt. `brain_score` verbucht einen solchen Turn als Fehlschlag mit dem eigenen Grund `model_output_envelope_invalid` (nicht als Erfolg und nicht als Nichtverfügbarkeit); der Circuit-Breaker bleibt unberührt, weil das Brain erreichbar war. Vor der Erfolgsverbuchung fordert die Bridge das Modell **höchstens einmal in derselben Konversation** (ohne `new_chat`) mit der Parserfehlermeldung zur Korrektur auf; bleibt die Antwort ungültig, scheitert der Request. Das Zeitbudget gilt weiterhin für die gesamte Anfrage inklusive Korrektur. Belege: `docs/proofs/T-953/`.

Viele Coding-Clients senden gleichzeitig mehrere Dutzend MCP-Werkzeuge mit sehr
langen Beschreibungen. Vor dem Browserturn wird der serialisierte Toolblock
deshalb stufenweise auf höchstens 64 KiB kompaktisiert: Werkzeugnamen und
Parameterschemata bleiben erhalten, nur Beschreibungstexte werden gekürzt. Das
verhindert den generischen Web-UI-Fehler „Something went wrong“, den ChatGPT
bei einem ungekürzten ZCode-Request mit 53 Werkzeugen reproduzierbar zeigte.
Falls selbst die beschreibungsfreie Schemaform zu groß ist, wird der Request
fail-closed mit einem erklärenden Providerfehler beendet.

Diese Schicht **führt das Tool nicht aus**. Die Ausführung gehört dem aufrufenden Harness, beispielsweise Deep Agents. Unbekannte Toolnamen, doppelte Call-IDs, ein falsches erzwungenes Tool oder reine Textausgabe bei `tool_choice=required` werden fail-closed als Providerfehler behandelt.

Die JSON- und API-Semantik ist lokal getestet. Fuer ChatGPT sind ein Webturn, ein Pi-0.84.4-Textturn und der vollstaendige Pi-`read`-Tool-Loop live belegt: Tooldefinition zum Browser, `tool_calls` zurueck zu Pi, lokale Ausfuehrung, `role=tool` zum Browser und finale Antwort mit einem zufaelligen Dateiinhalt. Der mitgelieferte Smoke-Test macht diese weiterhin provider- und modellabhaengige Formatstabilitaet reproduzierbar pruefbar. Ein anderes Brain oder Webmodell gilt erst nach demselben Tool-Smoke als belegt. Der Anthropic-Adapter nutzt denselben Browser-Uploadpfad fuer Base64-Bild-/Audio-Blöcke.

Ein Deep-Agents-Client kann nach erfolgreicher Live-Gegenprobe einen `ChatOpenAI`-Adapter mit `base_url=http://127.0.0.1:8788/v1` verwenden. Der dort konfigurierte API-Key ist lediglich der lokale `WEBAGENT_API_KEY`; er ersetzt keinen Login der Browser-Sitzung.

HTTP-Verbindungen werden bis zu einer festen Grenze von **acht** gleichzeitig bearbeitet. Uebersteigt die Zahl aktiver Verbindungen diese Grenze, antwortet die Bridge sofort mit **503 Service Unavailable** und dem Fehlercode overloaded; Clients sollen die Anfrage nach kurzer Wartezeit erneut stellen. Die Grenze schuetzt den lokalen Dienst gegen blockierte oder unvollstaendige HTTP-Anfragen. Sie ist **keine** globale Serialisierung der Browserruns: Browserturns werden ausschliesslich **je Brain** serialisiert (`BROWSER_RUN_LOCKS`, Schluessel ist das ascii-lowercase Brain), unterschiedliche Brains laufen parallel.

Bricht der Aufrufer waehrend eines Turn die TCP-Verbindung ab (T-946), beobachtet die Bridge das ueber einen zweiten Socket-Handle (`TcpClientPresence`, kurzer Peek mit 20 ms Lese-Timeout und sofortiger Wiederherstellung). Der per-Brain-Sperre wird vor und nach dem Warten auf die Sperre geprueft, ob der Client noch da ist; waehrend des Turn prueft der Wait-Poll denselben Zustand in beiden Phasen. Ein verwaisster Turn wird terminal mit `backend_status=client_disconnected` beendet, ruft `relay_stop`, verbucht in `brain_score` einen Fehlschlag mit `reason=client_disconnected` und gibt die Brain-Sperre frei. Eine Folgeanfrage an dasselbe Brain wartet damit nicht auf den verwaisten Turn. Bereits gesendete Prompts werden nicht stillschweigend erneut gesendet.

## References

[1] [Pi: Custom Providers](https://pi.dev/docs/latest/custom-provider)

[2] [Pi: Custom Models](https://pi.dev/docs/latest/models)

[3] [OpenAI: Create chat completion](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create/)

[4] [Anthropic: Messages API](https://platform.claude.com/docs/en/api/messages)

[5] [OpenAI: Retrieve a response](https://developers.openai.com/api/reference/cli/resources/responses/methods/retrieve)

[6] [OpenAI: Create a response](https://developers.openai.com/api/reference/cli/resources/responses/methods/create)

[7] [OpenAI: Image generation](https://developers.openai.com/api/docs/guides/image-generation)
[8] [Anthropic: Can Claude produce images?](https://support.anthropic.com/en/articles/9002504-can-claude-produce-images)
[9] [OpenAI: Audio API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create)
