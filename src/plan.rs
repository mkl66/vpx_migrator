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
//!     medias/(Wheel) <folder>.png               frontend media "(Type) name.ext"
//! ```

use crate::scan::{MEDIA, MediaIndex, PinMame, PopperGame, SourceTable};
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
    /// One switch per entry of scan::MEDIA
    pub media: [bool; MEDIA.len()],
}

impl Default for Options {
    fn default() -> Self {
        Self { ini: true, info: true, b2s: true, vbs: true, other: true, rom: true, nvram: false, media: MEDIA.map(|m| m.3) }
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
        ];
        const KEYS: [&str; MEDIA.len()] = ["media_wheel", "media_playfield", "media_backglass", "media_dmd", "media_topper", "media_audio", "media_audiolaunch", "media_loading"];
        for (k, v) in KEYS.into_iter().zip(self.media.iter_mut()) {
            f.push((k, v));
        }
        f
    }
}

/// A file to copy: from, to (relative to the table's folder)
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
}

pub struct Plan {
    pub items: Vec<(Kind, Item)>,
    /// Parts that were asked for but are not there
    pub missing: Vec<String>,
}

impl Plan {
    pub fn count(&self, kind: Kind) -> usize {
        self.items.iter().filter(|(k, _)| *k == kind).count()
    }
}

/// The files of table 't' for its folder named 'folder'
pub fn plan(t: &SourceTable, folder: &str, game: Option<&PopperGame>, media: Option<&MediaIndex>, pinmame: Option<&PinMame>, o: &Options) -> Plan {
    let mut items = Vec::new();
    let mut missing = Vec::new();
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
                    add(Kind::Side, c.clone(), format!("{folder}.directb2s").into());
                }
            }
            "info" if o.info => add(Kind::Side, c.clone(), format!("{folder}.info").into()),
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

    let rom = game.map(|g| g.rom.as_str()).filter(|r| !r.is_empty());
    if o.rom || o.nvram {
        match (rom, pinmame) {
            (None, _) if game.is_none() => missing.push("ROM: Tisch nicht in der Popper-Datenbank".into()),
            (None, _) => {} // a table without ROM (EM, original)
            (Some(_), None) => missing.push("ROM: ROM-Ordner unbekannt".into()),
            (Some(rom), Some(pm)) => {
                let key = rom.to_lowercase();
                if o.rom {
                    if pm.roms.contains(&key) {
                        add(Kind::Rom, pm.rom_file(rom), PathBuf::from("pinmame").join("roms").join(format!("{rom}.zip")));
                    } else {
                        missing.push(format!("ROM {rom}.zip nicht gefunden"));
                    }
                }
                if o.nvram && pm.nvrams.contains(&key) {
                    add(Kind::Rom, pm.nvram_file(rom), PathBuf::from("pinmame").join("nvram").join(format!("{rom}.nv")));
                }
            }
        }
    }

    if o.media.iter().any(|m| *m) {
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
    Plan { items, missing }
}

/// What is new in the source since a table was migrated: files of the plan (src, dst) that are
/// missing in the target, or differ in size, or are newer in the source. Reads the file system.
pub fn changes(files: &[(PathBuf, PathBuf)]) -> Vec<String> {
    changed(files).into_iter().map(|(_, text)| text).collect()
}

/// Like 'changes', with the index in 'files' of each changed file
pub fn changed(files: &[(PathBuf, PathBuf)]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, (src, dst)) in files.iter().enumerate() {
        let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Ok(s) = src.metadata() else { continue };
        match dst.metadata() {
            Err(_) => out.push((i, format!("noch nicht migriert: {name}"))),
            Ok(d) => {
                let newer = match (s.modified(), d.modified()) {
                    // a little tolerance for file systems with coarse times
                    (Ok(sm), Ok(dm)) => sm.duration_since(dm).is_ok_and(|diff| diff.as_secs() >= 2),
                    _ => false,
                };
                if newer || s.len() != d.len() {
                    out.push((i, format!("in der Quelle neuer: {name}")));
                }
            }
        }
    }
    out
}
