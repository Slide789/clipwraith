# Testanleitung RAM-Optimierungen

Installer aus dem CI-Build installieren. Den Speicher siehst du im
Task-Manager unter **Prozesse › Clipwraith** (aufklappen: die App und die
WebView2-Prozesse). Die Spalte „Arbeitsspeicher“ ist der Wert, den auch der
Mess-Workflow prüft.

## A. Bilder

1. Fünf große Screenshots kopieren (**Win+Umschalt+S**, Bildschirm ganz
   auswählen). Im Popup erscheinen die Vorschaubilder wie bisher.
2. Ein Bild auswählen und mit **Enter** einfügen, z. B. in Paint. Erwartet: das
   Bild in voller Größe, nicht die kleine Vorschau.
3. Clipwraith über das Tray beenden und neu starten, dann noch einmal ein altes
   Bild einfügen. Erwartet: volle Größe.
4. Einstellungen › Speicher › **Historie speichern** aus. Ein Bild einfügen:
   klappt weiterhin. Wieder an, Clipwraith neu starten, Bild einfügen: klappt.

## B. Popup im Hintergrund

1. Popup öffnen und schließen, dann zehn Texte kopieren und das Popup wieder
   öffnen. Erwartet: alle zehn Texte stehen oben, ohne Verzögerung.
2. Ein Secret kopieren (z. B. `ghp_aB3xaB3xaB3xaB3xaB3xaB3xaB3xaB3xaB3x`),
   Popup öffnen: Der Countdown-Ring läuft weiter wie bisher.

## C. Sparmodus

1. Einstellungen › Allgemein › **Sparmodus** an.
2. Popup schließen und 5 Minuten warten. Im Task-Manager verschwinden danach
   die WebView2-Prozesse unter Clipwraith (solange die Einstellungen
   geschlossen sind), der Speicher fällt auf wenige MB.
3. **Strg+Umschalt+V**: Das Popup öffnet sich nach einem kurzen Moment
   und zeigt die Historie. Einfügen mit Enter klappt in die vorherige App.
4. Sparmodus aus: Das Popup bleibt wieder dauerhaft geladen.
