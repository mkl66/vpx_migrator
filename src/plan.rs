//! What is copied where: the files of a table in the VPX 10.9 layout
//! (vpinball docs/FileLayout.md, "Table's folder organization"):
//!
//! ```text
//! Table Name (Manufacturer Year)/
//!     Table Name (Manufacturer Year).vpx        the table (keeps its file name)
//!     <table file>.ini / .vbs                   named after the table file
//!     <folder>.directb2s / .info                named after the folder
//!     pinmame/roms/<rom>.zip
//!     pinmame/nvram/<rom>.nv
//!     pinmame/altcolor/<rom>/                   PinMAME colorization (pin2dmd .pal/.vni/.pac)
//!     serum/<rom>/                              Serum colorization (.cRZ/.cROM/.cROMc)
//!     altsound/<rom>/
//!     pupvideos/<pack>/                         PuP pack
//!     medias/(Wheel) <folder>.png               frontend media "(Type) name.ext"
//! ```
//!
//! A folder with several tables: the files named after the folder (.info, media) belong to its
//! main table; a side table gets its backglass named after its table file, and no .info or media.

use crate::scan::{MEDIA, MediaIndex, PinMame, PopperGame, PupIndex, SourceTable};
use crate::script::ScriptInfo;
use std::path::PathBuf;

/// Which parts of a table are migrated (the .vpx always)
#[derive(Clone, PartialEq)]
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
    /// One switch per entry of scan::MEDIA
    pub media: [bool; MEDIA.len()],
}

impl Default for Options {
    fn default() -> Self {
        Self { ini: true, info: true, b2s: true, vbs: true, other: true, rom: true, nvram: false, altsound: true, altcolor: true, pup: true, media: MEDIA.map(|m| m.3) }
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
        ];
        const KEYS: [&str; MEDIA.len()] = ["media_wheel", "media_playfield", "media_backglass", "media_dmd", "media_topper", "media_audio", "media_audiolaunch", "media_loading"];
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
}

impl Kind {
    /// A whole folder is copied
    pub fn is_folder(self) -> bool {
        matches!(self, Kind::AltSound | Kind::AltColor | Kind::Pup)
    }
}

pub struct Plan {
    pub items: Vec<(Kind, Item)>,
    /// Parts that were asked for but are not there
    pub missing: Vec<String>,
    /// Parts left out because the table is a side table of its folder
    pub left_out: Vec<String>,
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
    pub game: Option<&'a PopperGame>,
    pub script: Option<&'a ScriptInfo>,
    pub media: Option<&'a MediaIndex>,
    pub pinmame: Option<&'a PinMame>,
    pub pup: Option<&'a PupIndex>,
}

/// The files of table 't' for its folder named 'folder', as its main table ('main') or a side table
pub fn plan(t: &SourceTable, folder: &str, main: bool, src: Sources, o: &Options) -> Plan {
    let Sources { game, script, media, pinmame, pup } = src;
    let mut items = Vec::new();
    let mut missing = Vec::new();
    let mut left_out = Vec::new();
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
                    let name = if main { folder } else { t.stem.as_str() };
                    add(Kind::Side, c.clone(), format!("{name}.directb2s").into());
                }
            }
            "info" if o.info && main => add(Kind::Side, c.clone(), format!("{folder}.info").into()),
            "info" if o.info => left_out.push(".info (gehört zum Haupttisch)".into()),
            "ini" => {
                has_ini = true;
                if o.ini {
                    add(Kind::Side, c.clone(), format!("{}.ini", t.stem).into());
                }
            }
            "vbs" if o.vbs => add(Kind::Side, c.clone(), format!("{}.vbs", t.stem).into()),
            "info" | "vbs" => {}
            _ if o.other => add(Kind::Side, c.clone(), file_name(c)),
            _ => {}
        }
    }
    if o.b2s && !has_b2s {
        missing.push("kein Backglass (.directb2s)".into());
    }
    if o.ini && !has_ini {
        missing.push("keine .ini".into());
    }

    // the ROM: from Popper, else from the script (cGameName)
    let rom = game.map(|g| g.rom.as_str()).filter(|r| !r.is_empty()).or_else(|| script.and_then(|s| s.rom.as_deref()).filter(|r| !r.is_empty()));
    let pinmame_parts = o.rom || o.nvram || o.altsound || o.altcolor;
    if pinmame_parts {
        match (rom, pinmame) {
            (None, _) if game.is_none() && script.is_none() => missing.push("ROM: Tisch nicht in der Popper-Datenbank".into()),
            (None, _) => {} // a table without ROM (EM, original)
            (Some(_), None) => missing.push("ROM: PinMAME-Ordner unbekannt".into()),
            (Some(rom), Some(pm)) => {
                let key = rom.to_lowercase();
                if o.rom {
                    match pm.rom_file(rom).filter(|_| pm.roms.contains(&key)) {
                        Some(f) => add(Kind::Rom, f, PathBuf::from("pinmame").join("roms").join(format!("{rom}.zip"))),
                        None => missing.push(format!("ROM {rom}.zip nicht gefunden")),
                    }
                }
                if o.nvram && pm.nvrams.contains(&key) {
                    if let Some(f) = pm.nvram_file(rom) {
                        add(Kind::Rom, f, PathBuf::from("pinmame").join("nvram").join(format!("{rom}.nv")));
                    }
                }
                if o.altsound {
                    if let Some((dir, name)) = pm.altsound_of(rom) {
                        add(Kind::AltSound, dir, PathBuf::from("altsound").join(name));
                    }
                }
                if o.altcolor {
                    if let Some((dir, name, serum)) = pm.altcolor_of(rom) {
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
        let mut wanted: Vec<&str> = named.iter().map(|s| s.as_str()).collect();
        wanted.extend(rom);
        match pup {
            Some(p) => match wanted.iter().find_map(|w| p.packs.get(&w.to_lowercase())) {
                Some(name) => add(Kind::Pup, p.dir.join(name), PathBuf::from("pupvideos").join(name)),
                None if !named.is_empty() => missing.push(format!("PuP-Pack {} nicht gefunden", named[0])),
                None => {}
            },
            None if !named.is_empty() => missing.push("PuP: PuP-Videos-Ordner fehlt".into()),
            None => {}
        }
    }

    if o.media.iter().any(|m| *m) && !main {
        left_out.push("Medien (gehören zum Haupttisch)".into());
    } else if o.media.iter().any(|m| *m) {
        match media {
            None => missing.push("Medien: Popper-Media-Ordner fehlt".into()),
            Some(m) => {
                // Popper names the media after GameName, usually the same as the table file
                let mut keys = vec![t.stem.to_lowercase()];
                if let Some(g) = game.filter(|g| !g.name.is_empty()) {
                    keys.insert(0, g.name.to_lowercase());
                }
                for (i, (_, vpx_type, label, _)) in MEDIA.iter().enumerate() {
                    if !o.media[i] {
                        continue;
                    }
                    let files: Vec<&PathBuf> = keys.iter().filter_map(|k| m.by_type.get(i).and_then(|t| t.get(k))).flatten().collect();
                    if files.is_empty() {
                        missing.push(format!("kein {label}"));
                    }
                    for f in files {
                        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        add(Kind::Media, f.clone(), PathBuf::from("medias").join(format!("({vpx_type}) {folder}.{ext}")));
                    }
                }
            }
        }
    }
    Plan { items, missing, left_out }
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
                parts.push(format!("{new} noch nicht migriert"));
            }
            if newer > 0 {
                parts.push(format!("{newer} in der Quelle neuer"));
            }
            out.push(format!("{parent}\\{name}: {} Datei(en) – {}", mine.len(), parts.join(", ")));
        } else if mine[0].missing {
            out.push(format!("noch nicht migriert: {name}"));
        } else {
            out.push(format!("in der Quelle neuer: {name}"));
        }
    }
    out
}

/// The changes in words (see changed and describe)
pub fn changes(files: &[(PathBuf, PathBuf)]) -> Vec<String> {
    describe(files, &changed(files))
}
