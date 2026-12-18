# Testanleitung Meilenstein 2: Secret-Schutz

Alle Testwerte unten sind Beispiele ohne echte Zugangsdaten. Kopiere sie zum
Beispiel aus dieser Datei im Browser oder aus dem Editor.

| Typ | Testwert |
|---|---|
| GitHub-Token | `ghp_aB3xaB3xaB3xaB3xaB3xaB3xaB3xaB3xaB3x` |
| AWS-Key | `AKIAIOSFODNN7EXAMPLE` |
| Passwort (Entropie) | `Xk9#mQ2!vL` |
| Kreditkarte | `4111 1111 1111 1111` |
| IBAN | `DE89 3704 0044 0532 0130 00` |
| Verbindungs-String | `postgres://admin:S3cr3t!@db.example.com/app` |
| Kein Secret (Kontrolle) | `a3f9c21`, `550e8400-e29b-41d4-a716-446655440000`, `getElementById` |

## 1. Erkennung und Maskierung

1. Installer aus dem CI-Build installieren und Clipwraith starten.
2. Den GitHub-Token kopieren und **Strg+Umschalt+V** drücken.
3. Erwartet: oberster Eintrag bernsteinfarben, `ghp_••••••••aB3x`, Meta
   „GitHub-Token · löscht in 1:5x“, Countdown-Ring rechts.
4. Die anderen Testwerte nacheinander kopieren: Jeder Secret-Typ erscheint
   maskiert mit seinem Namen. Die Kontrollwerte erscheinen normal.
5. Im Suchfeld nach `aB3x` suchen: kein Treffer. Nach `token` suchen: der
   GitHub-Token erscheint (Secrets werden nur über ihren Typ gefunden).

## 2. Einfügen funktioniert normal

1. Einen Testwert kopieren und sofort mit **Strg+V** in den Editor einfügen:
   Es klappt ganz normal.
2. Im Popup den maskierten Eintrag mit Enter einfügen: Der Klartext landet
   im Editor.

## 3. Gedrückt halten zum Anzeigen

1. Popup öffnen, Secret auswählen, Suchfeld leer lassen.
2. **Leertaste gedrückt halten**: Klartext mit Augen-Symbol und Rahmen.
   Loslassen: wieder maskiert. Nach 5 Sekunden maskiert es sich auch beim
   Halten.
3. Mit der Maus: Zeile gedrückt halten zeigt den Klartext, Loslassen fügt
   **nicht** ein. Kurzer Klick fügt ein.

## 4. Timer und Löschen

1. Tray-Menü > „Secrets löschen nach“ > **30 Sekunden**.
2. Einen Testwert kopieren, 30 Sekunden warten.
3. Erwartet: Strg+V fügt nichts mehr ein. Im Popup wird der Eintrag zur
   gestrichelten Zeile „verweht · gelöscht“ und verschwindet nach 10 Sekunden.
4. Gegenprobe: Secret kopieren, danach vor Ablauf normalen Text kopieren.
   Nach Ablauf ist der **normale Text noch in der Zwischenablage** (es wird nur
   gelöscht, wenn noch genau das Secret drin ist).
5. **Win+V** (falls der Windows-Zwischenablageverlauf an ist): Nach Ablauf
   sollte das Secret auch dort fehlen. Bitte melden, ob das zuverlässig klappt.
   Das ist der Teil, den ich ohne Windows nicht prüfen konnte.
6. Clipwraith über das Tray beenden, während ein Secret noch läuft: Die
   Zwischenablage wird dabei geleert.

## 5. Benachrichtigung

1. Secret kopieren: Ein Windows-Toast „GitHub-Token erkannt“ mit
   **Behalten** und **Kein Secret** erscheint (ohne Ton).
2. **Behalten**: Meta zeigt „behalten“, kein Countdown, wird nicht gelöscht.
3. **Kein Secret** (anderes Secret): Eintrag wird normal angezeigt. Denselben
   Text erneut kopieren: keine Meldung mehr (bis zum Neustart der App).
4. Im Popup gehen dieselben Aktionen mit **Strg+B** und **Strg+K** oder per
   Klick auf die Hinweise in der Fußzeile.
5. Bitte prüfen: Funktionieren die Buttons auch, wenn der Toast schon im
   Benachrichtigungscenter liegt?

## 6. Passwortmanager

1. Ein Passwort aus KeePassXC, Bitwarden oder 1Password kopieren.
2. Erwartet: Eintrag als „Passwort“ maskiert (die Apps markieren den Inhalt
   als privat) oder gar nicht aufgezeichnet (wenn die App „vom Überwachen
   ausschließen“ setzt). Beides ist richtig; bitte melden, welcher Fall
   bei deinem Passwortmanager eintritt.

## 7. Ausgeschlossene Apps

1. Etwas aus dem Editor kopieren, Popup öffnen, Eintrag auswählen, **Strg+E**.
2. Rückfrage bestätigen: Alle Einträge aus dem Editor verschwinden, neue
   Kopien aus dem Editor werden ignoriert.
3. Tray > „Einstellungsdatei öffnen…“: `excludedApps` enthält `notepad.exe`.
   Eintrag löschen, speichern: Nach etwa einer Sekunde wird wieder
   aufgezeichnet.

## 8. Inkognito

1. Tray > **Inkognito-Modus**: Das Tray-Symbol wird zum gestrichelten Umriss,
   im Popup steht „Inkognito – Aufzeichnung pausiert“.
2. Etwas kopieren: Es erscheint nicht in der Historie.
3. Im Popup **Fortsetzen** klicken oder im Tray wieder ausschalten.
