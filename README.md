# VPX Migrator

<img src="assets/logo.png" alt="Logo" width="160">

[Deutsch](README.de.md)

VPX Migrator converts a Visual Pinball X 10.8 table collection managed with PinUP Popper, PinballX or PinballY,
with all tables in a single folder, to the **VPX 10.9 layout, where every table has its own folder**. For each table, it copies
everything that belongs to it: the backglass, the `.ini` file, the ROM and NVRAM, AltSound, AltColor/Serum,
the PuP pack and the frontend media. Each file is renamed and placed where VPX 10.9 expects to find it.
What only the databases of the frontend and of VPin Studio knew goes into the `.info` file of the table.

The source is only read. The migrator copies, and it never moves or changes anything in the old collection.

## Download and start

Download the zip for your system from the [Releases](../../releases) page, unpack it and start the program:

- **Windows:** `vpx_migrator.exe`. No installation is needed. The program is not signed, so Windows SmartScreen
  may warn at the first start ("More info" → "Run anyway").
- **Linux:** `vpx_migrator`. If needed, make it executable first with `chmod +x vpx_migrator`. It needs glibc 2.39 or
  newer (`ldd --version`), e.g. Debian 13 or Ubuntu 24.04, and a graphical desktop.

The language is chosen at the **top right** (English / Deutsch). The first start uses the language of the system.
Beside it you choose the look: **Dark** or **Light** (brushed aluminium), **Blue** or **Green** (anodized aluminium).

## The window

### 1. Setup

The button **"⚙ Setup"** in the middle of the top line opens the window with the paths. It opens by itself as long as
the source or the target folder is not entered yet. Every change works at once; Escape or the ✕ closes the window.

| Field | What to enter |
|---|---|
| **Source-Table-Folder** | The folder of the old collection, with all `.vpx` files (e.g. `…\Visual Pinball\Tables`) |
| **Target-Table-Folder** | The new tables folder of VPX 10.9; each table gets a subfolder here |
| **VPX Exe** | VPinballX of VPX 10.9, used to start tables by double click |
| **Frontend database** | The table list of your frontend with the display names, ROM names and media names. **Popper:** `PUPDatabase.db`. **PinballX / PinballY:** the XML file of the system, e.g. `Databases\Visual Pinball\Visual Pinball.xml` (PinballY: usually `Visual Pinball X`); other XML files in its folder are read too |
| **Frontend media** | **Popper:** the folder with `Wheel`, `PlayField`, `BackGlass`, … (e.g. `PinUPSystem\POPMedia\Visual Pinball X`). **PinballX / PinballY:** the folder with `Wheel Images`, `Table Videos`, `Backglass Videos`, … (e.g. `Media\Visual Pinball`, PinballY: usually `Media\Visual Pinball X`). If a table has a picture but no video there, the picture is copied. Media whose names are only alike are found too, e.g. `Big Game.png` for `Big Game (Stern 1980)` |
| **PinMAME folder** | The folder with `roms`, `nvram`, `altsound`, `altcolor` and `VPMAlias.txt`. Leave it empty to use `VPinMAME` beside the VPX exe |
| **VPMU ROMs** | A further ROM folder for tables that run with VPMU (e.g. Stern SPIKE 2), if you keep these large ROMs apart from PinMAME |
| **PuP videos** | Popper's `PUPVideos` folder with the PuP packs |
| **VPin Studio folder** | The installation of VPin Studio (with `resources\vpin-studio.db`), if you use it. Its data goes into the `.info` |

Each field shows on its right whether it is usable, e.g. "✔ 812 tables" or "✖ folder not found". If a path is wrong, the
Setup button turns red, and resting the mouse on it shows what is wrong. All entries and
switches are saved: on Windows in `%APPDATA%\vpx_migrator`, on Linux in `~/.config/vpx_migrator`.

**Profiles:** for several collections (e.g. `SS`, `EM`, `Original`), **"+ New profile"** in the setup adds a further set of
all paths and switches. It starts as a copy of the current profile; then change its name and the paths that differ. Change between them
at the top right of the main window. Each profile keeps its own switches; for `EM` you can e.g. turn ROM off. "Delete profile" deletes only these
settings, no files.

**New versions:** at the start, the program asks GitHub for the number of the newest version. If there is a newer one, this
is shown at the top below the name of the program; a click opens the download page. Nothing is downloaded or installed
by itself. **"Tell me about new versions"** in the setup turns this off.

### 2. What is migrated (switches)

- **Table files:** `.ini`, `.info`, backglass (`.directb2s`), script (`.vbs`), and other files with the name of the table.
  The `.info` is more than a copy: see ["The .info file"](#the-info-file).
- **PinMAME:** ROM, NVRAM (high scores), AltSound, AltColor.
- **Media:** wheel, playfield video, backglass video, DMD video, topper, audio, launch audio, loading video, flyer, logo, help.
  They come from these folders:

  | Media | Popper | PinballX / PinballY | Name in `medias` (standard) |
  |---|---|---|---|
  | Flyer | `GameInfo` | `Media\Flyer Images\Front` (without a front page: the next one there is) | `(Flyer) <folder>.ext` |
  | Logo | `Logo` | – (they have no logos of tables) | `(Logo) <folder>.ext` |
  | Help | `GameHelp` | `Media\Instruction Cards` (of several cards the first one) | `(Help) <folder>.ext` |

  **Names of the media types:** the documentation of VPX 10.9 does not fix the names in the brackets yet. **"Media names ..."** in
  the setup opens a window where you choose them for each media type; they count for all profiles.
  - **"Names of the VPX documentation"** fills in the names the frontend of VPX uses at the moment: `ScoreView` for the DMD video,
    `GameInfo` for the flyer and `GameHelp` for the help card. **"Standard"** brings back the names of this program.
  - Sounds must begin with `Audio`, else VPX does not play them. The window warns of that.
  - If you like, the media already in the target folders of all profiles are renamed too. When there is a file with the
    new name already, both stay, and the log names them.
- **PuP:** the PuP pack of the table.
- **DMD:** the folder with the pictures, videos and fonts of **FlexDMD / UltraDMD** (see below).
- **Music:** the music the script plays with `PlayMusic` (see below).

The table (`.vpx`) itself is always copied.

### 3. Source tables (left)

Each row is a table of the source folder. On the right of a row you see:

- the ROM, red if it is missing in the PinMAME folder; an alias shows the ROM it stands for (`alias → rom`);
- **♪**: music was found;
- **Flex**: a FlexDMD / UltraDMD folder was found;
- **PuP**, **AC**, **AS**: a PuP pack, AltColor or AltSound was found;
- the files beside the table (`directb2s info ini …`);
- the number of media files and the size.

The colors of the table name:

- **✔ green:** migrated already.
- **light green:** migrated, but the source has something new (a newer or a missing file).
- **white:** not migrated yet.

**Hovering** over a table shows its wheel (80×80), the name and ROM of the frontend, and the list of files that are or will
be copied, with their names in the target. Anything missing is listed in red (e.g. "ROM … not found").

**Selecting tables:**
- Click selects one table.
- **Ctrl+click** adds a table to the selection or removes it; **Shift+click** selects a range.
- Pressing the mouse and **dragging up or down** draws a selection over several rows.
- **Ctrl+A** selects all shown tables, **Esc** clears the selection.
- The **filter** field shows only the tables whose name contains the text.
- The tick box **only news** beside it shows only the light green tables: migrated, but updated in the source or not
  complete. Both filters work together.

**Sorting:** the second line sorts the tables by name, size, year or maker, the arrow beside it turns the order around.
Year and maker come from the name, e.g. `(Stern 1980)`; tables without them are at the end.

**"Report …"** beside the setup button saves a list of all tables of the profile: status, ROM, the parts and media that are there, and what is
missing. As `.html` it is a page for the browser with a filter and sorting, as `.csv` a table for Excel. The column
"Missing" only lists parts whose switch is on.

### 4. Migrating

**Drag sideways** from a table (or from the selection) to the right:

- onto **"+ New folder"**: each table gets a folder of its own, named after the table;
- onto an **existing folder**: all dragged tables are copied into that folder.

Instead of dragging, you can also select the tables and click **"+ New folder"**.

**Several tables in one folder** (e.g. the variants of a table):
- The first table that goes into a folder is its **main table**. Its backglass, `.info` and media are named after
  the folder.
- Each further table gets these files named after its own table file. VPX 10.9 looks for the files of a table
  first by the name of the table file, then by the name of the folder.
- The program remembers which table is in which folder. So an update always copies the files of the right table.

**"Group …"** above the source tables finds the tables that belong together and shows them in a window:
- **Ticked** are tables with the same ROM (`cGameName`, also over `VPMAlias.txt` or the base ROM) and a related title, and
  tables with the same title, maker and year.
- **Suggestions** without a tick have only the same ROM, or only the same title and year. These are often other games that
  share a ROM.
- The dot (●) marks the **main table**: the new folder gets its name. The table without an addition and with the shortest
  title is chosen at first. "main table?" means that several are just as good.
- When a table of the group is migrated already, the others go into its folder. Migrated tables stay where they are.
- Only **"Migrate (n)"** copies the ticked tables, also those the filter hides at the moment.

If files are already in the target, a dialog asks: **Overwrite**, **Copy only missing** or **Cancel**. When several
tables are moved at once, the answer can apply to all of them.

### 5. Updating

When something is new in the source after the migration, the table turns **light green** (the `.info` only counts when it, or fields in it, are missing). Its tooltip lists what
is new. A **double click** on the table, or the button **"Migrate news (n)"**, copies only the new and changed files.

### 6. Target folders (right)

The colors are the same as in the source tables:

- **green:** all tables in the folder are up to date with the source.
- **light green:** there is something new in the source for at least one table in the folder. The tooltip shows what; in the
  opened folder, the table concerned is light green.
- **not colored:** the folder is empty, or a table in it does not come from the source folder of the current profile. The
  program then does not know whether it is up to date.

- **Resting the mouse** on a folder shows the number and total size of all files in it.
- **Click** selects a folder. The **arrow** or a **double click** opens it and shows its tables. In a folder with
  several tables, the main table is marked.
- **Double click on a table** in an opened folder starts it with VPX.
- **Right click → "Info …"** opens a window with all subfolders and files of the folder and their sizes. Of `cache`,
  `altsound` and `pupvideos` it only shows the number of files and their size. It is the default action of the
  menu: **Enter** runs it. **Escape** closes the window.
- **Right click → "Delete folder …"** moves the folder with everything in it to the recycle bin (trash). Its
  tables are then no longer marked as migrated in the source. On a drive without a recycle bin (e.g. a network
  drive), the system deletes for good.
- **↻** reads the target folder again.
- **"Check"** examines all folders of the target, also those that did not come from the migrator, and changes nothing:
  - **Errors (red):** damaged table files; tables whose ROM or base ROM is not in `pinmame/roms`. Only ROMs that PinMAME
    knows are reported; EM and original tables often have a name of their own in the script.
  - **Notes (yellow):** folders without a table, files and media that belong to no table of the folder (e.g. of an old
    version), the same table in several folders, and leftovers of interrupted copies.

  A click on a folder shows what is in it.

### 7. Status line and log (bottom)

While copying, you see the progress and a **Cancel** button. A cancelled table leaves no half-copied files behind.
The log lists every step: what was copied, skipped or missing.

## Split and full ROM sets

The zip of a ROM variant often has only the files that differ from the base ROM: `antar2.zip` also needs `antar.zip`.
The migrator knows the ROM sets of PinMAME and looks into the zip. If files are missing that are in the base ROM, the
base ROM is copied too. If it is not there, the tooltip and the log say so.

A full set has the files of several variants in one zip, e.g. `sc_18.zip` for Safe Cracker. PinMAME only looks for a
zip with the name of the ROM or of its base. So if `sc_18n11.zip` is missing or incomplete and `sc_18.zip` has all its
files, the migrator copies it as `sc_18n11.zip`. It finds such a zip by its contents, whatever its name is. If the zip
of the base ROM already has all files, only that is copied.

## VPMU and SPIKE ROMs

Tables with the plugin **VPMU** (Stern SPIKE 2, remakes by Chicago Gaming and others) need ROMs that can have several gigabytes.
They may be in a folder of their own: enter it in the setup under **"VPMU ROMs"**.

- When the ROM of a table (`cGameName` in the script, else the name from the frontend) is not in the PinMAME folder, the program
  looks for it there. If it is in both, the one in the PinMAME folder counts.
- Like any other ROM, it goes to `pinmame/roms` in the folder of the table. That is where VPMU looks first.
- The switch **ROM** counts for these ROMs too. Without it, they are not copied.

## ROM aliases

A table may ask for a ROM name that is only an alias: the `VPMAlias.txt` in the PinMAME folder maps it to the ROM
PinMAME really runs (lines `alias,rom`). The migrator reads this file and looks for the ROM, NVRAM, AltSound,
AltColor and PuP pack under the real ROM name (and then under the alias). The ROM is copied under its real name,
e.g. `pinmame/roms/afm_113b.zip` for the alias `afm_113`. The migrator also writes the alias to
`pinmame/alias.txt` in the folder of the table (`afm_113,afm_113b`), where VPX 10.9 reads it. If that file is already
there, only missing lines are added. Tables migrated before turn light green when their alias is missing.

## FlexDMD and UltraDMD

Many original tables draw their DMD with FlexDMD or UltraDMD and keep the pictures, videos and fonts for it in a
folder beside the tables, such as `acdc.UltraDMD`, `Fallout.FlexDMD` or `BloodMachinesDMD`. The migrator reads from the
script of a table which folder it uses, so the name of the folder does not matter. The folder is copied with its name
into the folder of the table, where the script looks for it. If the script names such a folder but it is not there,
the tooltip says so.

Folders that no script names are not copied, nor are the folders `user` and `cache`.

## Music

Tables play music with `PlayMusic "Aerosmith/0.mp3"` from the folder `music`, which all tables share. VPX 10.9 looks for
it in the folder `music` beside the table first. The migrator reads from the script which music a table plays and copies
only that, to `music/` in the folder of the table. A subfolder is copied whole, because the titles are often put together
while playing; files that lie directly in `music` are copied one by one.

The music is looked for in the folder `music` inside the source folder, then in the two folders above it (the `Music`
folder of the VPX installation), and at last in the `music` folders of the folders beside the source folder, as in
collections sorted into `Original`, `EM`, `SS` … If a script plays music that is not there, the tooltip says so.
Music used by several tables is copied for each of them.

## The .info file

With the switch `.info`, **every table** gets an `.info` file in the target, even when the source has none. It is the file VPX 10.9 and
its frontends read, so that they need no database of their own. It is put together from the `.info` beside the source table, the
database of the frontend, VPin Studio and, when nothing else is known, the file name and the script.

| Section | Content |
|---|---|
| `Info` | title, maker, year, type, themes, authors, ROM, description, numbers in the IPDB and the VPS database |
| `User` | rating (0–10), favorite, last start (UTC), number of starts, time played and tags |
| `VPX` | written by VPX itself; the migrator does not change it |
| `PinUP` | all that Popper knows of the table: every filled field, statistics, notes, rules and playlists. With PinballX and PinballY the section is called `PinballX` or `PinballY` and also has what is in `Statistics.ini` or `GameStats.csv` |
| `VPinStudio` | what VPin Studio knows of the table, the high score with its history (as text), and the entry of the VPS database |

- What `Info` and `User` already say **stays**; only gaps are filled. The sections of the databases follow the databases.
- Popper playlists made by hand also become tags, which VPX can filter by. Playlists made by a query are only in the section
  `PinUP`; those with a random choice or a limit ("Just Added") are left out.
- When Popper and VPin Studio name different VPS entries, the one whose name fits the table counts, else that of Popper.
- An `.info` that is already in the target is completed, never replaced. When fields are missing in it, the table turns light green.
- Only what VPin Studio knows of tables is taken: no players, credentials, competitions or templates of high score cards.

## The layout in the target

```text
Table Name (Manufacturer Year)/
    Table Name (Manufacturer Year).vpx        the table (keeps its file name)
    <table file>.ini / .vbs                   named after the table file
    <folder>.directb2s / .info                named after the folder (main table)
    pinmame/roms/<rom>.zip                    see "Split and full ROM sets"
    pinmame/alias.txt                         only if the ROM name is an alias
    pinmame/nvram/<rom>.nv
    pinmame/altcolor/<rom>/                   PinMAME colorization (pin2dmd .pal/.vni/.pac)
    serum/<rom>/                              Serum colorization (.cRZ/.cROM/.cROMc)
    altsound/<rom>/
    pupvideos/<pack>/                         PuP pack
    <name>.UltraDMD/, <name>DMD/ …            pictures, videos and fonts of FlexDMD / UltraDMD
    music/<name>/ …                           music of the table
    medias/(Wheel) <folder>.png               frontend media "(Type) name.ext"
```

## Building

Rust (stable) is needed:

```
cargo build --release
```

The program is then in `target/release/`. `cargo test --release` runs the tests.
