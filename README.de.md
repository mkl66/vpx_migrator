# VPX Migrator

<img src="assets/logo.png" alt="Logo" width="160">

[English](README.md)

Bringt eine Tischsammlung von Visual Pinball X 10.8, bei der alle Tische in einem Ordner liegen und mit PinUP Popper,
PinballX oder PinballY verwaltet werden, in das **Layout von VPX 10.9 mit einem Ordner pro Tisch**. Mit jedem Tisch kopiert das Programm
Backglass, `.ini`, ROM, NVRAM, AltSound, AltColor/Serum, PuP-Pack und Frontend-Medien. Jede Datei bekommt
den Namen und den Platz, den VPX 10.9 erwartet. Was bisher nur in den Datenbanken des Frontends und von VPin Studio
stand, kommt in die `.info`-Datei des Tisches.

Die Quelle wird nur gelesen. Der Migrator kopiert; er verschiebt nichts und ändert nichts an der alten Sammlung.

## Herunterladen und starten

Lade das ZIP für dein System von der Seite [Releases](../../releases) herunter, entpacke es und starte das Programm:

- **Windows:** `vpx_migrator.exe`. Eine Installation ist nicht nötig. Das Programm ist nicht signiert; Windows
  SmartScreen kann beim ersten Start warnen („Weitere Informationen“ → „Trotzdem ausführen“).
- **Linux:** `vpx_migrator`. Falls nötig, vorher mit `chmod +x vpx_migrator` ausführbar machen. Nötig sind glibc 2.39
  oder neuer (`ldd --version`), z. B. Debian 13 oder Ubuntu 24.04, und eine grafische Oberfläche.

Die Sprache stellst du **rechts oben** ein (English / Deutsch). Beim ersten Start gilt die Sprache des Systems.
Daneben wählst du das Aussehen: **Dunkel** oder **Hell** (gebürstetes Aluminium), **Blau** oder **Grün** (eloxiertes Aluminium).

## Das Fenster

### 1. Setup

Der Knopf **„⚙ Setup“** in der Mitte der obersten Zeile öffnet das Fenster mit den Pfaden. Es geht von selbst auf,
solange Quell- oder Zielordner noch fehlen. Jede Änderung wirkt sofort; Escape oder das ✕ schließt das Fenster.

| Feld | Was hinein gehört |
|---|---|
| **Source-Table-Folder** | Der Ordner der alten Sammlung mit allen `.vpx`-Dateien (z. B. `…\Visual Pinball\Tables`) |
| **Target-Table-Folder** | Der neue Tische-Ordner von VPX 10.9; jeder Tisch bekommt hier einen Unterordner |
| **VPX Exe** | VPinballX von VPX 10.9, zum Starten von Tischen per Doppelklick |
| **Frontend-Datenbank** | Die Tischliste deines Frontends mit Anzeigenamen, ROM-Namen und Mediennamen. **Popper:** `PUPDatabase.db`. **PinballX / PinballY:** die XML-Datei des Systems, z. B. `Databases\Visual Pinball\Visual Pinball.xml` (PinballY: meist `Visual Pinball X`); weitere XML-Dateien in ihrem Ordner werden mitgelesen |
| **Frontend-Medien** | **Popper:** der Ordner mit `Wheel`, `PlayField`, `BackGlass`, … (z. B. `PinUPSystem\POPMedia\Visual Pinball X`). **PinballX / PinballY:** der Ordner mit `Wheel Images`, `Table Videos`, `Backglass Videos`, … (z. B. `Media\Visual Pinball`, PinballY: meist `Media\Visual Pinball X`). Hat ein Tisch dort ein Bild, aber kein Video, wird das Bild kopiert. Auch ähnlich benannte Medien werden gefunden, z. B. `Big Game.png` für `Big Game (Stern 1980)` |
| **PinMAME-Ordner** | Der Ordner mit `roms`, `nvram`, `altsound`, `altcolor` und `VPMAlias.txt`. Leer lassen, um `VPinMAME` neben der VPX-Exe zu nehmen |
| **VPMU-ROMs** | Ein weiterer ROM-Ordner für Tische, die mit VPMU laufen (z. B. Stern SPIKE 2), wenn du diese großen ROMs getrennt von PinMAME aufbewahrst |
| **PuP-Videos** | Poppers Ordner `PUPVideos` mit den PuP-Packs |
| **VPin-Studio-Ordner** | Die Installation von VPin Studio (mit `resources\vpin-studio.db`), wenn du es benutzt. Seine Daten kommen in die `.info` |

Rechts neben jedem Feld steht, ob es brauchbar ist, z. B. „✔ 812 Tische“ oder „✖ Ordner nicht gefunden“. Stimmt ein
Pfad nicht, wird der Setup-Knopf rot, und die Maus darauf zeigt, was falsch ist. Alle
Eingaben und Schalter werden gespeichert: unter Windows in `%APPDATA%\vpx_migrator`, unter Linux in
`~/.config/vpx_migrator`.

**Profile:** Für mehrere Sammlungen (z. B. `SS`, `EM`, `Original`) legt **„+ Neues Profil“** im Setup einen weiteren Satz
aller Pfade und Schalter an. Er beginnt als Kopie des aktuellen Profils; ändere dann den Namen und die Pfade, die anders sind. Gewechselt
wird oben rechts im Hauptfenster. Jedes Profil merkt sich seine Schalter; bei `EM` kannst du z. B. ROM ausschalten. „Profil löschen“ löscht nur diese Einstellungen,
keine Dateien.

**Neue Versionen:** Beim Start fragt das Programm auf GitHub nach der Nummer der neuesten Version. Gibt es eine neuere,
steht das oben unter dem Programmnamen; ein Klick öffnet die Seite zum Herunterladen. Es wird nichts von selbst geladen
oder installiert. Im Setup lässt sich das mit **„Auf neue Versionen hinweisen“** abschalten.

### 2. Was migriert wird (Schalter)

- **Tischdateien:** `.ini`, `.info`, Backglass (`.directb2s`), Script (`.vbs`) und weitere Dateien mit dem Namen des Tisches.
  Die `.info` wird nicht nur kopiert: siehe [„Die .info-Datei“](#die-info-datei).
- **PinMAME:** ROM, NVRAM (Highscores), AltSound, AltColor.
- **Medien:** Wheel, Playfield-Video, Backglass-Video, DMD-Video, Topper, Audio, Launch-Audio, Loading-Video, Flyer, Logo, Help.
  Sie kommen aus diesen Ordnern:

  | Medien | Popper | PinballX / PinballY | Name in `medias` (Standard) |
  |---|---|---|---|
  | Flyer | `GameInfo` | `Media\Flyer Images\Front` (ohne Vorderseite: die nächste vorhandene Seite) | `(Flyer) <Folder>.ext` |
  | Logo | `Logo` | – (dort gibt es keine Logos von Tischen) | `(Logo) <Folder>.ext` |
  | Help | `GameHelp` | `Media\Instruction Cards` (bei mehreren Karten die erste) | `(Help) <Folder>.ext` |

  **Namen der Medientypen:** Die Dokumentation von VPX 10.9 legt die Namen in den Klammern noch nicht fest. **„Medien-Namen …“**
  im Setup öffnet ein Fenster, in dem du sie für jeden Medientyp selbst bestimmst; sie gelten für alle Profile.
  - **„Namen der VPX-Doku“** trägt die Namen ein, die das Frontend von VPX zurzeit benutzt: `ScoreView` für das DMD-Video,
    `GameInfo` für den Flyer und `GameHelp` für die Help-Karte. **„Standard“** stellt die Namen dieses Programms wieder her.
  - Töne müssen mit `Audio` beginnen, sonst spielt VPX sie nicht ab. Das Fenster warnt davor.
  - Auf Wunsch werden auch die Medien umbenannt, die schon in den Zielordnern aller Profile liegen. Gibt es dort bereits eine
    Datei mit dem neuen Namen, bleiben beide, und das Protokoll nennt sie.
- **PuP:** der PuP-Pack des Tisches.
- **DMD:** der Ordner mit den Bildern, Videos und Schriften von **FlexDMD / UltraDMD** (siehe unten).
- **Musik:** die Musik, die das Script mit `PlayMusic` spielt (siehe unten).

Der Tisch (`.vpx`) selbst wird immer kopiert.

### 3. Quell-Tische (links)

Jede Zeile ist ein Tisch des Quellordners. Rechts in der Zeile stehen:

- die ROM, rot, wenn sie im PinMAME-Ordner fehlt; bei einem Alias steht die ROM dabei, für die er steht (`alias → rom`);
- **♪**: Musik wurde gefunden;
- **Flex**: ein FlexDMD-/UltraDMD-Ordner wurde gefunden;
- **PuP**, **AC**, **AS**: ein PuP-Pack, AltColor oder AltSound wurde gefunden;
- die Dateien neben dem Tisch (`directb2s info ini …`);
- die Zahl der Mediendateien und die Größe.

Die Farben des Tischnamens:

- **✔ grün:** schon migriert.
- **hellgrün:** migriert, aber in der Quelle gibt es Neues (eine neuere oder eine fehlende Datei).
- **weiß:** noch nicht migriert.

**Fährst du mit der Maus über einen Tisch**, siehst du sein Wheel (80×80), den Namen und die ROM aus dem Frontend sowie die
Liste der Dateien, die kopiert werden oder wurden, mit ihren Namen im Ziel. Was fehlt, steht rot darunter
(z. B. „ROM … nicht gefunden“).

**Tische auswählen:**
- Ein Klick wählt einen Tisch.
- **Strg+Klick** nimmt einen Tisch zur Auswahl hinzu oder heraus; **Shift+Klick** wählt einen Bereich.
- Maus drücken und **senkrecht ziehen** zieht eine Auswahl über mehrere Zeilen auf.
- **Strg+A** wählt alle angezeigten Tische, **Esc** hebt die Auswahl auf.
- Das Feld **Filter** zeigt nur die Tische, deren Name den Text enthält.
- Die Tickbox **nur Neues** daneben zeigt nur die hellgrünen Tische: migriert, aber in der Quelle aktualisiert oder
  nicht vollständig. Beide Filter wirken zusammen.

**Sortieren:** Die zweite Zeile sortiert die Tische nach Name, Größe, Jahr oder Hersteller, der Pfeil daneben dreht die
Reihenfolge um. Jahr und Hersteller kommen aus dem Namen, z. B. `(Stern 1980)`; Tische ohne diese Angabe stehen am Ende.

**„Bericht …“** neben dem Setup-Knopf speichert eine Liste aller Tische des Profils: Status, ROM, vorhandene Teile und Medien und was fehlt. Als
`.html` ist es eine Seite für den Browser mit Filter und Sortierung, als `.csv` eine Tabelle für Excel. In der Spalte
„Fehlt“ stehen nur Teile, deren Schalter eingeschaltet ist.

### 4. Migrieren

**Waagrecht ziehen**, von einem Tisch (oder der Auswahl) nach rechts:

- auf **„+ Neuer Folder“**: Jeder Tisch bekommt einen eigenen Ordner mit seinem Namen;
- auf einen **bestehenden Folder**: Alle gezogenen Tische werden in diesen Ordner kopiert.

Statt zu ziehen, kannst du die Tische auch auswählen und auf **„+ Neuer Folder“** klicken.

**Mehrere Tische in einem Folder** (z. B. die Varianten eines Tisches):
- Der erste Tisch, der in einen Folder kommt, ist sein **Haupttisch**. Sein Backglass, seine `.info` und seine
  Medien heißen wie der Folder.
- Jeder weitere Tisch bekommt diese Dateien unter dem Namen seiner eigenen Tischdatei. VPX 10.9 sucht die Dateien
  eines Tisches zuerst unter dem Namen der Tischdatei, dann unter dem Namen des Ordners.
- Das Programm merkt sich, welcher Tisch in welchem Folder liegt. Ein Update kopiert so immer die Dateien des
  richtigen Tisches.

**„Gruppieren …“** über den Quell-Tischen sucht die Tische, die zusammengehören, und zeigt sie in einem Fenster:
- **Angehakt** sind Tische mit gleicher ROM (`cGameName`, auch über `VPMAlias.txt` oder die Basis-ROM) und verwandtem
  Titel, und Tische mit gleichem Titel, Hersteller und Jahr.
- **Vorschläge** ohne Häkchen haben nur die gleiche ROM oder nur gleichen Titel und Jahr. Oft sind das andere Spiele, die
  sich eine ROM teilen.
- Der Punkt (●) markiert den **Haupttisch**: Nach ihm heißt der neue Folder. Vorgewählt ist der Tisch ohne Zusatz und mit
  dem kürzesten Titel. Steht „Haupttisch?“ dabei, kommen mehrere gleich gut in Frage.
- Ist ein Tisch der Gruppe schon migriert, kommen die anderen in seinen Folder. Migrierte Tische bleiben, wo sie sind.
- Erst **„Migrieren (n)“** kopiert die angehakten Tische, auch die, die der Filter gerade ausblendet.

Liegen im Ziel schon Dateien, fragt ein Dialog: **Überschreiben**, **Nur fehlende kopieren** oder **Abbrechen**.
Werden mehrere Tische auf einmal migriert, kann die Antwort für alle gelten.

### 5. Aktualisieren

Gibt es nach der Migration Neues in der Quelle, wird der Tisch **hellgrün** (bei der `.info` zählt nur, wenn sie oder Felder darin fehlen). Sein Tooltip zeigt, was neu ist. Ein
**Doppelklick** auf den Tisch oder der Knopf **„Neues migrieren (n)“** kopiert nur die neuen und geänderten Dateien.

### 6. Ziel-Folder (rechts)

Die Farben sind die gleichen wie bei den Quell-Tischen:

- **grün:** Alle Tische im Folder sind auf dem Stand der Quelle.
- **hellgrün:** Für mindestens einen Tisch im Folder gibt es in der Quelle Neues. Der Tooltip zeigt, was; im aufgeklappten
  Folder ist der betroffene Tisch hellgrün.
- **ohne Farbe:** Der Folder ist leer, oder ein Tisch darin stammt nicht aus dem Quellordner des aktuellen Profils. Ob er
  aktuell ist, weiß das Programm dann nicht.

- **Bleibt die Maus** auf einem Folder stehen, erscheinen Anzahl und Gesamtgröße aller Dateien darin.
- **Klick** wählt einen Folder. Der **Pfeil** oder ein **Doppelklick** klappt ihn auf und zeigt seine Tische. In
  einem Folder mit mehreren Tischen ist der Haupttisch markiert.
- **Doppelklick auf einen Tisch** in einem aufgeklappten Folder startet ihn mit VPX.
- **Rechtsklick → „Info …“** öffnet ein Fenster mit allen Unterordnern und Dateien des Folders und ihren Größen. Von
  `cache`, `altsound` und `pupvideos` zeigt es nur die Anzahl der Dateien und deren Größe. Es ist die Standard-Aktion des Menüs: **Enter** führt sie aus. **Escape** schließt das Fenster.
- **Rechtsklick → „Folder löschen …“** verschiebt den Folder mit allem, was darin liegt, in den Papierkorb. Seine
  Tische sind danach in der Quelle nicht mehr als migriert markiert. Auf einem Laufwerk ohne Papierkorb
  (z. B. einem Netzlaufwerk) löscht das System endgültig.
- **↻** liest den Zielordner neu ein.
- **„Prüfen“** untersucht alle Folder im Ziel, auch solche, die nicht vom Migrator stammen, und ändert dabei nichts:
  - **Fehler (rot):** beschädigte Tischdateien; Tische, deren ROM oder Basis-ROM nicht in `pinmame/roms` liegt. Gemeldet
    werden nur ROMs, die PinMAME kennt; EM- und Original-Tische tragen im Script oft einen eigenen Namen ein.
  - **Hinweise (gelb):** Folder ohne Tisch, Dateien und Medien, die zu keinem Tisch des Folders gehören (z. B. von einer
    alten Version), derselbe Tisch in mehreren Foldern und Reste abgebrochener Kopien.

  Ein Klick auf einen Folder zeigt seinen Inhalt.

### 7. Statuszeile und Protokoll (unten)

Während des Kopierens siehst du den Fortschritt und einen Knopf **Abbrechen**. Ein abgebrochener Tisch hinterlässt
keine halb kopierten Dateien. Das Protokoll nennt jeden Schritt: was kopiert, übersprungen oder nicht gefunden wurde.

## Gesplittete und vollständige ROM-Sets

Das ZIP einer ROM-Variante enthält oft nur die Dateien, die vom Basis-ROM abweichen: `antar2.zip` braucht auch
`antar.zip`. Der Migrator kennt die ROM-Sets von PinMAME und sieht in das ZIP hinein. Fehlen dort Dateien, die im
Basis-ROM stecken, kopiert er das Basis-ROM mit. Ist es nicht da, steht das im Tooltip und im Protokoll.

Ein vollständiges Set hat die Dateien mehrerer Varianten in einem ZIP, z. B. `sc_18.zip` für Safe Cracker. PinMAME sucht
aber nur ein ZIP mit dem Namen des ROMs oder seines Basis-ROMs. Fehlt `sc_18n11.zip` oder ist es unvollständig, und
`sc_18.zip` enthält alle nötigen Dateien, kopiert der Migrator es deshalb als `sc_18n11.zip`. Er erkennt so ein ZIP am
Inhalt, egal wie es heißt. Hat schon das ZIP des Basis-ROMs alle Dateien, wird nur dieses kopiert.

## VPMU und SPIKE-ROMs

Tische mit dem Plugin **VPMU** (Stern SPIKE 2, Remakes von Chicago Gaming u. a.) brauchen ROMs, die mehrere Gigabyte groß sein
können. Sie dürfen in einem eigenen Ordner liegen: Trage ihn im Setup unter **„VPMU-ROMs“** ein.

- Findet sich die ROM eines Tisches (`cGameName` im Script, sonst der Name aus dem Frontend) nicht im PinMAME-Ordner, sucht das
  Programm sie dort. Gibt es sie in beiden, gilt die aus dem PinMAME-Ordner.
- Sie kommt wie jede andere ROM nach `pinmame/roms` im Folder des Tisches. Dort sucht VPMU zuerst.
- Der Schalter **ROM** gilt auch für diese ROMs. Ohne ihn werden sie nicht kopiert.

## ROM-Aliase

Ein Tisch kann einen ROM-Namen verlangen, der nur ein Alias ist: Die `VPMAlias.txt` im PinMAME-Ordner ordnet ihn
der ROM zu, die PinMAME wirklich startet (Zeilen `alias,rom`). Der Migrator liest diese Datei und sucht ROM, NVRAM,
AltSound, AltColor und PuP-Pack unter dem echten ROM-Namen (danach unter dem Alias). Die ROM wird unter ihrem echten
Namen kopiert, z. B. `pinmame/roms/afm_113b.zip` für den Alias `afm_113`. Der Migrator
schreibt den Alias außerdem in `pinmame/alias.txt` im Ordner des Tisches (`afm_113,afm_113b`), dort liest ihn VPX 10.9.
Gibt es die Datei schon, kommen nur fehlende Zeilen dazu. Früher migrierte Tische werden hellgrün, wenn ihr Alias fehlt.

## FlexDMD und UltraDMD

Viele Original-Tische zeichnen ihr DMD mit FlexDMD oder UltraDMD. Die Bilder, Videos und Schriften dafür liegen in
einem Ordner neben den Tischen, z. B. `acdc.UltraDMD`, `Fallout.FlexDMD` oder `BloodMachinesDMD`. Der Migrator liest aus
dem Script eines Tisches, welchen Ordner er benutzt; auf den Namen des Ordners kommt es also nicht an. Der Ordner wird
unter seinem Namen in den Folder des Tisches kopiert, wo das Script ihn sucht. Nennt das Script einen solchen Ordner,
der nicht da ist, steht das im Tooltip.

Ordner, die kein Script nennt, werden nicht kopiert, ebenso wenig die Ordner `user` und `cache`.

## Musik

Tische spielen Musik mit `PlayMusic "Aerosmith/0.mp3"` aus dem Ordner `music`, den sich alle Tische teilen. VPX 10.9 sucht
sie zuerst im Ordner `music` neben dem Tisch. Der Migrator liest aus dem Script, welche Musik ein Tisch spielt, und
kopiert nur diese, nach `music/` im Folder des Tisches. Ein Unterordner wird ganz kopiert, weil die Titel oft erst beim
Spielen zusammengesetzt werden; Dateien direkt in `music` kommen einzeln mit.

Gesucht wird im Ordner `music` im Source-Table-Folder, dann in den zwei Ordnern darüber (der Ordner `Music` der
VPX-Installation) und zuletzt in den `music`-Ordnern neben dem Source-Table-Folder, wie in Sammlungen, die in `Original`,
`EM`, `SS` … sortiert sind. Spielt ein Script Musik, die nicht da ist, steht das im Tooltip. Musik, die mehrere Tische
benutzen, wird für jeden von ihnen kopiert.

## Die .info-Datei

Mit dem Schalter `.info` bekommt **jeder Tisch** im Ziel eine `.info`-Datei, auch wenn die Quelle keine hat. Das ist die Datei, die
VPX 10.9 und seine Frontends lesen, damit sie keine eigene Datenbank brauchen. Zusammengesetzt wird sie aus der `.info` neben dem
Quell-Tisch, der Datenbank des Frontends, VPin Studio und, wenn sonst nichts bekannt ist, dem Dateinamen und dem Script.

| Abschnitt | Inhalt |
|---|---|
| `Info` | Titel, Hersteller, Jahr, Typ, Themen, Autoren, ROM, Beschreibung, IPDB- und VPS-Nummer |
| `User` | Bewertung (0–10), Favorit, letzter Start (UTC), Anzahl der Starts, Spielzeit und Tags |
| `VPX` | schreibt VPX selbst; der Migrator ändert ihn nicht |
| `PinUP` | alles, was Popper über den Tisch weiß: alle ausgefüllten Felder, Statistik, Notizen, Regeln und Playlisten. Bei PinballX und PinballY heißt der Abschnitt `PinballX` bzw. `PinballY` und enthält auch `Statistics.ini` bzw. `GameStats.csv` |
| `VPinStudio` | die Angaben von VPin Studio zum Tisch, der Highscore mit seinem Verlauf (als Text) und der Eintrag der VPS-Datenbank |

- Was in `Info` und `User` schon steht, **bleibt**; nur Lücken werden gefüllt. Die Abschnitte der Datenbanken folgen den Datenbanken.
- Von Hand angelegte Popper-Playlisten werden auch zu Tags, nach denen VPX filtern kann. Playlisten aus einer Abfrage stehen nur im
  Abschnitt `PinUP`; solche mit Zufall oder Begrenzung („Just Added“) fehlen.
- Nennen Popper und VPin Studio verschiedene VPS-Einträge, gilt der, dessen Name zum Tisch passt, sonst der von Popper.
- Eine `.info`, die schon im Ziel liegt, wird ergänzt und nie ersetzt. Fehlen darin Felder, wird der Tisch hellgrün.
- Aus VPin Studio kommen nur Angaben zum Tisch: keine Spieler, Zugangsdaten, Wettbewerbe oder Vorlagen für Highscore-Karten.

## Das Layout im Ziel

```text
Tischname (Hersteller Jahr)/
    Tischname (Hersteller Jahr).vpx           der Tisch (behält seinen Dateinamen)
    <Tischdatei>.ini / .vbs                   nach der Tischdatei benannt
    <Folder>.directb2s / .info                nach dem Folder benannt (Haupttisch)
    pinmame/roms/<rom>.zip                    siehe „Gesplittete und vollständige ROM-Sets“
    pinmame/alias.txt                         nur wenn der ROM-Name ein Alias ist
    pinmame/nvram/<rom>.nv
    pinmame/altcolor/<rom>/                   PinMAME-Colorization (pin2dmd .pal/.vni/.pac)
    serum/<rom>/                              Serum-Colorization (.cRZ/.cROM/.cROMc)
    altsound/<rom>/
    pupvideos/<pack>/                         PuP-Pack
    <Name>.UltraDMD/, <Name>DMD/ …            Bilder, Videos und Schriften von FlexDMD / UltraDMD
    music/<Name>/ …                           Musik des Tisches
    medias/(Wheel) <Folder>.png               Frontend-Medien „(Typ) Name.ext“
```

## Bauen

Benötigt wird Rust (stable):

```
cargo build --release
```

Das Programm liegt dann in `target/release/`. `cargo test --release` führt die Tests aus.
