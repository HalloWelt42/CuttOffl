# Spracherkennung über eine Leitstelle

CuttOffl kann Untertitel aus dem Gesprochenen schreiben. Das Modell dafür läuft nicht in der App, sondern hinter einer
Leitstelle im eigenen Netz. Ist keine eingerichtet, gibt es die Taste nicht, und die App baut keine Verbindung auf.

## Einrichten

In der Leitstelle einen Zugang anlegen, der nur `hoeren` darf, und seinen Schlüssel in eine Datei legen. Dann:

    bash tools/leitstelle_einrichten.sh https://<Leitstelle> <Schlüsseldatei> [Kennung des Modells]

Das Skript prüft den Zugang und legt zwei Dateien in den Datenordner der App: `leitstelle.json` mit Adresse und Modell,
`leitstelle.schluessel` mit dem Schlüssel, nur für den eigenen Benutzer lesbar. Nach einem Neustart steht die Anbindung
unter Einstellungen, Spracherkennung. Dort lässt sich das Modell wechseln.

Das Zertifikat prüft die App mit den Stammzertifikaten des Mac. Eine eigene Zertifikatsstelle muss dort also als
vertrauenswürdig eingetragen sein.

Beim ersten Mal fragt macOS, ob CuttOffl Geräte im lokalen Netzwerk finden darf. Ohne diese Erlaubnis erreicht die App
die Leitstelle nicht; ändern lässt sie sich in den Systemeinstellungen unter Datenschutz & Sicherheit.

## Was die App fragt

| Anfrage | Zweck |
|---|---|
| `GET /v1/dienste` | Welche Modelle zuhören können (`hoeren` in `faehigkeiten`) und erlaubt sind |
| `POST /v1/dienste/<Modell>/v1/audio/transcriptions` | Ein Abschnitt Ton als WAV, `response_format=verbose_json` |

Köpfe: `Authorization` mit dem Schlüssel, `X-Leitstelle-Titel` "Untertitel", `X-Leitstelle-Arbeit` mit einer Kennung je
Erkennung. Aus der Antwort zählen die Wörter mit ihren Zeiten. Nennt ein Modell nur Sätze, verteilt die App deren Wörter
nach ihrer Länge.

## Regeln

- Es geht nur Ton hinaus, nie ein Bild und nie ein Dateiname.
- Lange Aufnahmen gehen in Abschnitten von höchstens fünf Minuten, getrennt an der leisesten Stelle. Stille wird
  übersprungen.
- Immer nur eine Erkennung zur selben Zeit, eine nach der anderen. Der Export wartet nicht darauf.
- Für die Antwort gibt es keine Frist, denn die Leitstelle startet ein Modell erst bei Bedarf. Abbrechen geht jederzeit.
- Lehnt die Leitstelle ab, steht ihr Grund als Meldung im Fenster. Von selbst versucht die App es nicht noch einmal.
