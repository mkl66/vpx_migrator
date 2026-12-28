//! What is copied where: the files of a table in the VPX 10.9 layout
//! (vpinball docs/FileLayout.md, "Table's folder organization"):
//!
//! ```text
//! Table Name (Manufacturer Year)/
//!     Table Name (Manufacturer Year).vpx        the table (keeps its file name)
//!     <table file>.ini / .vbs                   named after the table file
//!     <folder>.directb2s / .info                named after the folder (the .info is made, see info.rs)
//!     pinmame/roms/<rom>.zip
//!     pinmame/nvram/<rom>.nv
//!     pinmame/altcolor/<rom>/                   PinMAME colorization (pin2dmd .pal/.vni/.pac)
//!     serum/<rom>/                              Serum colorization (.cRZ/.cROM/.cROMc)
//!     altsound/<rom>/
//!     pupvideos/<pack>/                         PuP pack
//!     <name>.UltraDMD/, <name>DMD/ ...          pictures, videos and fonts of FlexDMD / UltraDMD
//!     music/<as in the script>/...               music the script plays with PlayMusic
//!     medias/(Wheel) <folder>.png               frontend media "(Type) name.ext"
//! ```
//!
//! A folder with several tables: the files named after the folder (.directb2s, .info, media) are
//! those of its main table; the other tables get theirs named after their table file. VPX looks
//! for the files of a table first by the name of its table file, then by the name of its folder.

use crate::scan::{MEDIA, MediaIndex, PinMame, Game, PupIndex, SourceTable, Vpmu};
use crate::script::ScriptInfo;
use std::path::PathBuf;

/// Which parts of a table are migrated (the .vpx always)
#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub ini: bool,
    pub info: bool,
    pub b2s: bool,
    pub vbs: bool,
    /// Other files of the same name (.txt, .pdf, ...)
    pub other: bool,
    pub rom: bool,
    pub nvram: bool,
    pub altsound: bool,
    pub altcolor: bool,
    pub pup: bool,
    /// The folders of FlexDMD / UltraDMD beside the table
    pub flex: bool,
    /// The music the script plays with PlayMusic
    pub music: bool,
    /// One switch per entry of scan::MEDIA
    pub media: [bool; MEDIA.len()],
}

impl Default for Options {
    fn default() -> Self {
        Self { ini: true, info: true, b2s: true, vbs: true, other: true, rom: true, nvram: false, altsound: true, altcolor: true, pup: true, flex: true, music: true, media: MEDIA.map(|m| m.3) }
    }
}

impl Options {
    /// The switches with their names in the configuration file
    pub fn fields(&mut self) -> Vec<(&'static str, &mut bool)> {
        let mut f: Vec<(&'static str, &mut bool)> = vec![
            ("opt_ini", &mut self.ini),
            ("opt_info", &mut self.info),
            ("opt_b2s", &mut self.b2s),
            ("opt_vbs", &mut self.vbs),
            ("opt_other", &mut self.other),
            ("opt_rom", &mut self.rom),
            ("opt_nvram", &mut self.nvram),
            ("opt_altsound", &mut self.altsound),
            ("opt_altcolor", &mut self.altcolor),
            ("opt_pup", &mut self.pup),
            ("opt_flexdmd", &mut self.flex),
            ("opt_music", &mut self.music),
        ];
        const KEYS: [&str; MEDIA.len()] = ["media_wheel", "media_playfield", "media_backglass", "media_dmd", "media_topper", "media_audio", "media_audiolaunch", "media_loading", "media_flyer", "media_logo", "media_help"];
        for (k, v) in KEYS.into_iter().zip(self.media.iter_mut()) {
            f.push((k, v));
        }
        f
    }
}

/// A file or a folder to copy: from, to (relative to the table's folder)
pub struct Item {
    pub src: PathBuf,
    pub rel: PathBuf,
}

/// The kind of a planned file, for the overview
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Table,
    Side,
    Rom,
    Media,
    AltSound,
    AltColor,
    Pup,
    Flex,
    Music,
    MusicFile,
}

impl Kind {
    /// A whole folder is copied
    pub fn is_folder(self) -> bool {
        matches!(self, Kind::AltSound | Kind::AltColor | Kind::Pup | Kind::Flex | Kind::Music)
    }
}

pub struct Plan {
    pub items: Vec<(Kind, Item)>,
    /// Parts that were asked for but are not there
    pub missing: Vec<String>,
    /// Worth knowing, not missing (as a ROM alias)
    pub notes: Vec<String>,
    /// The ROM aliases the table needs in pinmame/alias.txt
    pub aliases: Vec<crate::alias::Alias>,
    /// The .info: not copied, but put together from the one in the source and the databases
    pub info: Option<crate::info::Work>,
}

impl Plan {
    pub fn count(&self, kind: Kind) -> usize {
        self.items.iter().filter(|(k, _)| *k == kind).count()
    }
    pub fn has(&self, kind: Kind) -> bool {
        self.count(kind) > 0
    }
}

/// Where the parts of a table come from (what is not known yet is None)
#[derive(Clone, Copy, Default)]
pub struct Sources<'a> {
    pub game: Option<&'a Game>,
    pub script: Option<&'a ScriptInfo>,
    pub media: Option<&'a MediaIndex>,
    pub pinmame: Option<&'a PinMame>,
    pub pup: Option<&'a PupIndex>,
    /// The ROMs of VPMU, in a folder of their own
    pub vpmu: Option<&'a Vpmu>,
    pub studio: Option<&'a std::sync::Arc<crate::studio::Studio>>,
    /// The names of the media types; None: the standard ones
    pub names: Option<&'a crate::media_names::Names>,
}

/// The files of table 't' for its folder named 'folder', as its main table ('main') or a side table
/// The names the frontend may give the media of a table: its own name for them, usually the same as the table file
fn media_keys(t: &SourceTable, game: Option<&Game>) -> Vec<String> {
    let mut keys = vec![t.stem.to_lowercase()];
    if let Some(g) = game.filter(|g| !g.name.is_empty()) {
        keys.insert(0, g.name.to_lowercase());
    }
    keys
}

/// The wheel picture of a table in the frontend media (a picture format, not a video)
pub fn wheel(t: &SourceTable, game: Option<&Game>, media: Option<&MediaIndex>) -> Option<PathBuf> {
    let picture = |f: &&PathBuf| f.extension().is_some_and(|e| ["png", "apng", "jpg", "jpeg"].contains(&e.to_string_lossy().to_lowercase().as_str()));
    media?.find(0, &media_keys(t, game), game.and_then(|g| g.title.as_ref())).into_iter().find(picture).cloned()
}

/// The ROM of a table in the folder of VPMU: its name and its zip. A ROM that PinMAME has is not looked for there.
/// The name in the script counts first: with that VPMU starts, and the frontend often knows only that of an older game
pub fn vpmu_rom<'a>(game: Option<&'a Game>, script: Option<&'a ScriptInfo>, pinmame: Option<&PinMame>, vpmu: Option<&'a Vpmu>) -> Option<(String, &'a PathBuf)> {
    let vpmu = vpmu?;
    for rom in [script.and_then(|s| s.rom.as_deref()), game.map(|g| g.rom.as_str())].into_iter().flatten().filter(|r| !r.is_empty()) {
        if pinmame.is_some_and(|pm| pm.rom_found(rom).is_some()) {
            return None;
        }
        let names = pinmame.map_or_else(|| vec![rom.to_string()], |pm| pm.rom_names(rom));
        if let Some(hit) = names.into_iter().find_map(|n| vpmu.rom_file(&n).map(|f| (n, f))) {
            return Some(hit);
        }
    }
    None
}

pub fn plan(t: &SourceTable, folder: &str, main: bool, src: Sources, o: &Options) -> Plan {
    let Sources { game, script, media, pinmame, pup, vpmu, studio, names } = src;
    let mut items = Vec::new();
    let mut missing = Vec::new();
    let mut notes = Vec::new();
    let mut aliases: Vec<crate::alias::Alias> = Vec::new();
    // the name of the files of the table that are named after the folder for its main table
    let own = if main { folder } else { t.stem.as_str() };
    let mut add = |kind: Kind, src: PathBuf, rel: PathBuf| {
        if !items.iter().any(|(_, i): &(Kind, Item)| i.rel == rel) {
            items.push((kind, Item { src, rel }));
        }
    };
    let file_name = |p: &PathBuf| p.file_name().map(PathBuf::from).unwrap_or_default();

    add(Kind::Table, t.vpx.clone(), file_name(&t.vpx));
    let (mut has_b2s, mut has_ini) = (false, false);
    for c in &t.companions {
        let ext = c.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "directb2s" => {
                has_b2s = true;
                if o.b2s {
                    add(Kind::Side, c.clone(), format!("{own}.directb2s").into());
                }
            }
            "ini" => {
                has_ini = true;
                if o.ini {
                    add(Kind::Side, c.clone(), format!("{}.ini", t.stem).into());
                }
            }
            "vbs" if o.vbs => add(Kind::Side, c.clone(), format!("{}.vbs", t.stem).into()),
            // the .info is made, see below
            "info" | "vbs" => {}
            _ if o.other => add(Kind::Side, c.clone(), file_name(c)),
            _ => {}
        }
    }
    let info = o.info.then(|| {
        let there = t.companions.iter().find(|c| c.extension().is_some_and(|e| e.eq_ignore_ascii_case("info")));
        crate::info::Work::new(format!("{own}.info").into(), there.cloned(), &t.stem, script.and_then(|s| s.rom.as_deref()), game, studio)
    });
    if o.b2s && !has_b2s {
        missing.push(tr!("no backglass (.directb2s)", "kein Backglass (.directb2s)").into());
    }
    if o.ini && !has_ini {
        missing.push(tr!("no .ini", "keine .ini").into());
    }

    // the ROM: from the frontend, else from the script (cGameName)
    let big = vpmu_rom(game, script, pinmame, vpmu);
    if let Some((name, file)) = big.as_ref().filter(|_| o.rom) {
        add(Kind::Rom, file.to_path_buf(), PathBuf::from("pinmame").join("roms").join(format!("{name}.zip")));
    }
    let rom = big.as_ref().map(|(n, _)| n.as_str()).or_else(|| game.map(|g| g.rom.as_str())).filter(|r| !r.is_empty()).or_else(|| script.and_then(|s| s.rom.as_deref()).filter(|r| !r.is_empty()));
    let pinmame_parts = o.rom || o.nvram || o.altsound || o.altcolor;
    if pinmame_parts {
        match (rom, pinmame) {
            (None, _) if game.is_none() && script.is_none() => missing.push(tr!("ROM: table not in the frontend database", "ROM: Tisch nicht in der Frontend-Datenbank").into()),
            (None, _) => {} // a table without ROM (EM, original)
            (Some(_), None) if big.is_some() => {}
            (Some(_), None) => missing.push(tr!("ROM: PinMAME folder unknown", "ROM: PinMAME-Ordner unbekannt").into()),
            (Some(rom), Some(pm)) => {
                // with an alias (VPMAlias.txt) PinMAME runs another ROM: its files are looked for under both names
                let names = pm.rom_names(rom);
                let real = pm.resolve(rom);
                // the script can ask for an alias although the frontend names the ROM itself
                for name in [Some(rom), script.and_then(|s| s.rom.as_deref())].into_iter().flatten().filter(|n| !n.is_empty()) {
                    let real = pm.resolve(name);
                    // not when only the ROM with the name of the alias is there: the line would lead away from it
                    let own_rom = pm.rom_found(name).is_some_and(|n| n.eq_ignore_ascii_case(name));
                    if !real.eq_ignore_ascii_case(name) && !own_rom && !aliases.iter().any(|(a, _)| a.eq_ignore_ascii_case(name)) {
                        notes.push(trf!("ROM {name} is an alias of {real} (noted in pinmame/alias.txt)", "ROM {name} ist ein Alias von {real} (steht in pinmame/alias.txt)"));
                        aliases.push((name.to_string(), real));
                    }
                }
                if o.rom && big.is_none() {
                    match pm.rom_found(rom) {
                        Some(n) => {
                            for (f, to) in pm.rom_zips(&n) {
                                // a full set is copied with the name of the ROM: PinMAME does not find it otherwise
                                let from = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                                if !from.eq_ignore_ascii_case(&to) {
                                    notes.push(trf!("ROM {to}.zip is made from the full set {from}.zip", "ROM {to}.zip entsteht aus dem vollständigen Set {from}.zip"));
                                }
                                add(Kind::Rom, f, PathBuf::from("pinmame").join("roms").join(format!("{to}.zip")));
                            }
                            // a split set without its base
                            for base in pm.zips.get(&n.to_lowercase()).into_iter().flat_map(|z| &z.missing) {
                                missing.push(trf!("base ROM {base}.zip not found (needed by {n}.zip)", "Basis-ROM {base}.zip nicht gefunden ({n}.zip braucht es)"));
                            }
                        }
                        None if names.len() > 1 => missing.push(trf!("ROM {real}.zip (alias {rom}) not found", "ROM {real}.zip (Alias {rom}) nicht gefunden")),
                        None => missing.push(trf!("ROM {rom}.zip not found", "ROM {rom}.zip nicht gefunden")),
                    }
                }
                if o.nvram {
                    if let Some(n) = names.iter().find(|n| pm.nvrams.contains(&n.to_lowercase())) {
                        if let Some(f) = pm.nvram_file(n) {
                            add(Kind::Rom, f, PathBuf::from("pinmame").join("nvram").join(format!("{n}.nv")));
                        }
                    }
                }
                if o.altsound {
                    if let Some((dir, name)) = names.iter().find_map(|n| pm.altsound_of(n)) {
                        add(Kind::AltSound, dir, PathBuf::from("altsound").join(name));
                    }
                }
                if o.altcolor {
                    if let Some((dir, name, serum)) = names.iter().find_map(|n| pm.altcolor_of(n)) {
                        let rel = if serum { PathBuf::from("serum").join(name) } else { PathBuf::from("pinmame").join("altcolor").join(name) };
                        add(Kind::AltColor, dir, rel);
                    }
                }
            }
        }
    }

    if o.pup {
        // the pack the script names, else one named like the ROM
        let named: Vec<&String> = script.map(|s| s.pup.iter().collect()).unwrap_or_default();
        let mut wanted: Vec<String> = named.iter().map(|s| s.to_string()).collect();
        wanted.extend(rom.map(str::to_string));
        // also a pack named like the ROM of the alias
        if let (Some(rom), Some(pm)) = (rom, pinmame) {
            wanted.push(pm.resolve(rom));
        }
        match pup {
            Some(p) => match wanted.iter().find_map(|w| p.packs.get(&w.to_lowercase())) {
                Some(name) => add(Kind::Pup, p.dir.join(name), PathBuf::from("pupvideos").join(name)),
                None if !named.is_empty() => missing.push(trf!("PuP pack {} not found", "PuP-Pack {} nicht gefunden", named[0])),
                None => {}
            },
            None if !named.is_empty() => missing.push(tr!("PuP: PuP videos folder missing", "PuP: PuP-Videos-Ordner fehlt").into()),
            None => {}
        }
    }

    // the script finds its FlexDMD / UltraDMD folder beside the table file: it keeps its name
    if let Some(s) = script.filter(|_| o.flex) {
        let found: Vec<&PathBuf> = s.folders.iter().filter_map(|f| t.folders.get(f)).collect();
        if let Some(f) = s.folders.iter().find(|f| f.ends_with(".ultradmd") || f.ends_with(".flexdmd")).filter(|_| found.is_empty()) {
            missing.push(trf!("FlexDMD folder {f} not found", "FlexDMD-Ordner {f} nicht gefunden"));
        }
        for dir in found {
            add(Kind::Flex, dir.clone(), file_name(dir));
        }
    }
    // PlayMusic "Kiss/1.mp3" looks in the folder music beside the table. Folders are copied whole:
    // the titles are often put together while playing
    if let Some(s) = script.filter(|_| o.music) {
        let mut found = false;
        for (path, is_dir) in s.music.iter().filter_map(|m| t.music.get(m)) {
            add(if *is_dir { Kind::Music } else { Kind::MusicFile }, path.clone(), PathBuf::from("music").join(file_name(path)));
            found = true;
        }
        if let Some(m) = s.plays.as_ref().filter(|_| !found) {
            missing.push(trf!("music {m} not found", "Musik {m} nicht gefunden"));
        }
    }

    if o.media.iter().any(|m| *m) {
        match media {
            None => missing.push(tr!("Media: frontend media folder missing", "Medien: Ordner der Frontend-Medien fehlt").into()),
            Some(m) => {
                let keys = media_keys(t, game);
                for (i, (_, standard, ..)) in MEDIA.iter().enumerate() {
                    let prefix = crate::media_names::prefix(names.map_or(standard, |n| &n[i]));
                    let label = crate::scan::media_label(i);
                    if !o.media[i] {
                        continue;
                    }
                    let files = m.find(i, &keys, game.and_then(|g| g.title.as_ref()));
                    if files.is_empty() {
                        missing.push(trf!("no {label}", "kein {label}"));
                    }
                    for f in files {
                        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        add(Kind::Media, f.clone(), PathBuf::from("medias").join(format!("{prefix}{own}.{ext}")));
                    }
                }
            }
        }
    }
    Plan { items, missing, notes, aliases, info }
}

/// The files to copy: folders are replaced by the files in them. (from, to) -> (from, to)
pub fn expand(files: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for (src, dst) in files {
        if src.is_dir() {
            out.extend(crate::scan::walk(src).into_iter().map(|(f, rel)| (f, dst.join(rel))));
        } else {
            out.push((src.clone(), dst.clone()));
        }
    }
    out
}

/// A file that is new in the source since the migration
pub struct Change {
    /// The entry of the planned files it belongs to
    pub item: usize,
    pub src: PathBuf,
    pub dst: PathBuf,
    /// Not in the target at all (else newer or of another size)
    pub missing: bool,
}

/// What is new in the source since a table was migrated: files of the plan (src, absolute dst;
/// folders are looked into) that are missing in the target, or differ in size, or are newer in the source.
pub fn changed(files: &[(PathBuf, PathBuf)]) -> Vec<Change> {
    let mut out = Vec::new();
    for (item, pair) in files.iter().enumerate() {
        for (src, dst) in expand(std::slice::from_ref(pair)) {
            let Ok(s) = src.metadata() else { continue };
            let missing = match dst.metadata() {
                Err(_) => true,
                Ok(d) => {
                    let newer = match (s.modified(), d.modified()) {
                        // a little tolerance for file systems with coarse times
                        (Ok(sm), Ok(dm)) => sm.duration_since(dm).is_ok_and(|diff| diff.as_secs() >= 2),
                        _ => false,
                    };
                    if !newer && s.len() == d.len() {
                        continue;
                    }
                    false
                }
            };
            out.push(Change { item, src, dst, missing });
        }
    }
    out
}

/// The changes in words: one line per file, one per folder
pub fn describe(files: &[(PathBuf, PathBuf)], changes: &[Change]) -> Vec<String> {
    let mut out = Vec::new();
    for (item, (src, dst)) in files.iter().enumerate() {
        let mine: Vec<&Change> = changes.iter().filter(|c| c.item == item).collect();
        if mine.is_empty() {
            continue;
        }
        let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if src.is_dir() {
            let parent = dst.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let new = mine.iter().filter(|c| c.missing).count();
            let newer = mine.len() - new;
            let mut parts = Vec::new();
            if new > 0 {
                parts.push(trf!("{new} not migrated yet", "{new} noch nicht migriert"));
            }
            if newer > 0 {
                parts.push(trf!("{newer} newer in the source", "{newer} in der Quelle neuer"));
            }
            out.push(trf!("{parent}{}{name}: {} file(s) – {}", "{parent}{}{name}: {} Datei(en) – {}", std::path::MAIN_SEPARATOR, mine.len(), parts.join(", ")));
        } else if mine[0].missing {
            out.push(trf!("not migrated yet: {name}", "noch nicht migriert: {name}"));
        } else {
            out.push(trf!("newer in the source: {name}", "in der Quelle neuer: {name}"));
        }
    }
    out
}

/// The changes in words (see changed and describe)
pub fn changes(files: &[(PathBuf, PathBuf)]) -> Vec<String> {
    describe(files, &changed(files))
}
