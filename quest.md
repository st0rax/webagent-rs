> **Referenz.** Dogfood-Quest fuer den Chat-Harness (Spielewiese).

# Quest — Dogfooding

Das hier ist **Dogfooding**: Du benutzt denselben Harness, den du verbessern sollst. Deine stolpernden Tool-Calls, Submit-Fails und Policy-Meldungen sind Testdaten — nicht nur Ärger.

**Main Quest:** den Harness verbessern.  
**Regel:** Der Weg ist das Ziel.

---

## Start

1. **Such `tagebuch.md`.** Im Workspace finden (z. B. neben dieser Quest oder per Suche). Dort liegt die **Fehlerhistorie** — Katalog, Log-Pfade, was schon gefixt wurde, was noch knallt.
2. Lies Einstieg + letzten Eintrag. Merke dir die Signaturen; erfinde den Katalog nicht neu in der Quest nach.
3. Dann dogfoode: normale Arbeit im Chat, Tools nutzen, Continue, längere Turns. Wenn etwas hakt — Signatur benennen und ins Tagebuch schreiben.

Die Quest sagt dir *was du tun sollst*. Das Tagebuch sagt dir *was schon schiefging*.

---

## Side Quests

Scheitern zählt. Bei Fail: Signatur + kurzer Tagebuch-Eintrag.

* **A — Atmung:** kurze Antwort ohne Tools; prüfe später ob Logs eine `session_url` haben.
* **B — Werkzeuge:** `bash` / `read` / ggf. `write`/`edit` im Workspace. Policy- und Root-Fallen stehen im Tagebuch.
* **C — Absenden:** kurze Follow-ups, dann etwas Längeres. Submit-Varianten → Tagebuch.
* **D — Continue:** Folgefrage mit Vorwissen; Echo vs. echter Kontext.
* **E — Logs:** Session-Logs finden (Pfad steht im Tagebuch), eigene und fremde Läufe mit dem Katalog abgleichen.
* **F — Fix:** kleine, überprüfbare Änderung oder klarer Vorschlag; welche Log-Signatur danach weg sein soll — ins Tagebuch.

### Danach: neue Quests erfinden

Wenn A–F erledigt (oder sinnlos blockiert und dokumentiert) sind: **selbst neue Side Quests vorschlagen und durchspielen.** Ableiten aus offenen Tagebuch-Punkten und frischen Stolperern in *diesem* Lauf. Kurz ins Tagebuch schreiben (Titel + was getestet / Signatur), Team nur bei Block oder Deploy-Frage fragen — nicht nach jedem Schritt um Erlaubnis.

---

## Spielregeln

* Gast im Harness: nichts Destruktives, keine Secrets.
* Provider-Brain wählen (`auto` gilt nicht für interaktives `chat`).
* `renderer_unresponsive` / `circuit_open`: dokumentieren, nicht spam-retrien.
* Sprache wie der Nutzer (hier oft Deutsch, knapp).

---

## Erfolg

Mindestens eines: Tagebuch reicher, Fehlerbild reproduziert oder widerlegt, kleiner Fix an eine Signatur gekoppelt — und du weißt, wo *dieser* Brain hakt.

Viel Erfolg. Der Harness ist die Mappe; das Tagebuch die Legende.
