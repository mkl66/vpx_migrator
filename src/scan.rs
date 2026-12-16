//! Reading the source folder (old layout: all tables in one folder), the target folder
//! (new layout: one folder per table) and the PinUP Popper database.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A table of the source folder: the .vpx and the files of the same name beside it
pub struct SourceTable {
    /// The file name without .vpx, also the name of its new folder
    pub stem: String,
    pub vpx: PathBuf,
    /// Files with the same name and another extension (.directb2s, .ini, .vbs, .info, ...)
    pub companions: Vec<PathBuf>,
    /// Size of all its files in bytes
    pub size: u64,
    /// The subfolders of the source folder: name (lower case) -> path; the same for all tables
    pub folders: std::sync::Arc<HashMap<String, PathBuf>>,
    /// What is in the music folder: name (lower case) -> path, is a folder; the same for all tables
    pub music: std::sync::Arc<HashMap<String, (PathBuf, bool)>>,
}

/// The folders and files in the music folders: beside the tables, then that of the VPX installation
/// above them ("Music" beside "Tables"), at last those of the folders beside this one: collections
/// sorted into Original, EM, SS ... often keep the music of all in one of them
fn scan_music(tables: &Path) -> HashMap<String, (PathBuf, bool)> {
    let mut found = HashMap::new();
    let mut dirs: Vec<PathBuf> = tables.ancestors().take(3).map(Path::to_path_buf).collect();
    let mut beside: Vec<PathBuf> = tables.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p != tables).collect();
    beside.sort();
    dirs.extend(beside);
    for dir in dirs {
        for entry in std::fs::read_dir(dir.join("music")).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name != "cache" {
                found.entry(name).or_insert((entry.path(), meta.is_dir()));
            }
        }
    }
    found
}

/// Subfolders of a tables folder that belong to VPX or to all tables, not to one table's DMD
const COMMON_FOLDERS: [&str; 10] = ["cache", "user", "music", "scripts", "tables", "pinmame", "vpinmame", "altsound", "altcolor", "pupvideos"];

impl SourceTable {
    /// The extensions of the companions, e.g. "directb2s ini"
    pub fn companion_text(&self) -> String {
        let mut ext: Vec<String> = self.companions.iter().filter_map(|p| p.extension().map(|e| e.to_string_lossy().to_lowercase())).collect();
        ext.sort();
        ext.join(" ")
    }
}

/// A folder of the target folder
pub struct TargetFolder {
    pub name: String,
    pub path: PathBuf,
    /// The .vpx files in it
    pub tables: Vec<String>,
}

/// What the target folder holds
pub struct Target {
    pub folders: Vec<TargetFolder>,
    /// File names (lower case) of all .vpx files in the folders -> the folder it is in
    pub vpx_names: HashMap<String, PathBuf>,
    /// (folder, .vpx file name lower case) of all tables
    pub pairs: std::collections::HashSet<(PathBuf, String)>,
}

impl Target {
    /// Whether table 'vpx' (file name) is in 'folder'
    pub fn has(&self, folder: &Path, vpx: &str) -> bool {
        self.pairs.contains(&(folder.to_path_buf(), vpx.to_lowercase()))
    }
}

fn is_vpx(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpx"))
}

fn sort_key(s: &str) -> String {
    s.to_lowercase()
}

/// The tables directly in 'dir' (not in its subfolders)
pub fn scan_source(dir: &Path) -> Result<Vec<SourceTable>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // all files, grouped by their name without extension
    let mut groups: HashMap<String, Vec<(PathBuf, u64)>> = HashMap::new();
    let mut folders = HashMap::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !COMMON_FOLDERS.contains(&name.as_str()) {
                folders.insert(name, entry.path());
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(stem) = path.file_stem() else { continue };
        groups.entry(stem.to_string_lossy().to_lowercase()).or_default().push((path, meta.len()));
    }
    let folders = std::sync::Arc::new(folders);
    let music = std::sync::Arc::new(scan_music(dir));
    let mut tables = Vec::new();
    for files in groups.into_values() {
        let Some((vpx, _)) = files.iter().find(|(p, _)| is_vpx(p)) else { continue };
        let vpx = vpx.clone();
        let stem = vpx.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let size = files.iter().map(|(_, s)| s).sum();
        let companions = files.into_iter().map(|(p, _)| p).filter(|p| *p != vpx).collect();
        tables.push(SourceTable { stem, vpx, companions, size, folders: folders.clone(), music: music.clone() });
    }
    tables.sort_by_cached_key(|t| sort_key(&t.stem));
    Ok(tables)
}

/// The subfolders of 'dir' and the tables in them
pub fn scan_target(dir: &Path) -> Result<Target, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut folders = Vec::new();
    let mut vpx_names = HashMap::new();
    let mut pairs = std::collections::HashSet::new();
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        let mut tables: Vec<String> = std::fs::read_dir(&path)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_vpx(p)).filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect())
            .unwrap_or_default();
        tables.sort_by_cached_key(|t| sort_key(t));
        for t in &tables {
            vpx_names.insert(t.to_lowercase(), path.clone());
            pairs.insert((path.clone(), t.to_lowercase()));
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        folders.push(TargetFolder { name, path, tables });
    }
    folders.sort_by_cached_key(|f| sort_key(&f.name));
    Ok(Target { folders, vpx_names, pairs })
}

/// What Popper knows of a table
#[derive(Clone)]
pub struct PopperGame {
    /// GameName: the name of its media files
    pub name: String,
    pub display: String,
    pub rom: String,
}

/// The games of the Popper database, by their file name without .vpx (lower case). Opened read only.
pub fn read_popper(db: &Path) -> Result<HashMap<String, PopperGame>, String> {
    use rusqlite::{Connection, OpenFlags};
    let err = |e: rusqlite::Error| format!("{}: {e}", db.display());
    let con = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
    let mut stmt = con.prepare("SELECT GameFileName, GameDisplay, ROM, GameName FROM Games").map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?)))
        .map_err(err)?;
    let mut games = HashMap::new();
    for (file, display, rom, name) in rows.flatten() {
        let Some(file) = file else { continue };
        let file = file.trim();
        let stem = if file.to_lowercase().ends_with(".vpx") { &file[..file.len() - 4] } else { file };
        games.insert(stem.to_lowercase(), PopperGame { name: name.unwrap_or_default().trim().to_string(), display: display.unwrap_or_default().trim().to_string(), rom: rom.unwrap_or_default().trim().to_string() });
    }
    Ok(games)
}

/// A folder name made from a table name: no characters Windows forbids, no dot or blank at the end
pub fn folder_name(stem: &str) -> String {
    let name: String = stem.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c }).collect();
    let name = name.trim_end_matches(['.', ' ']).trim_start();
    if name.is_empty() { "_".into() } else { name.into() }
}

/// The media types of Popper that can be migrated: Popper's folder, the VPX 10.9 type of medias/(Type) name.ext,
/// the label of the switch and whether it is on by default
pub const MEDIA: [(&str, &str, &str, bool); 8] = [
    ("Wheel", "Wheel", "Wheel", true),
    ("PlayField", "Playfield", "Playfield-Video", true),
    ("BackGlass", "Backglass", "Backglass-Video", true),
    ("DMD", "DMD", "DMD-Video", false),
    ("Topper", "Topper", "Topper", false),
    ("Audio", "Audio", "Audio", false),
    ("AudioLaunch", "AudioLaunch", "Launch-Audio", false),
    ("Loading", "Loading", "Loading-Video", false),
];

/// The label of entry 'i' of MEDIA in the current language
pub fn media_label(i: usize) -> &'static str {
    const ENGLISH: [&str; 8] = ["Wheel", "Playfield video", "Backglass video", "DMD video", "Topper", "Audio", "Launch audio", "Loading video"];
    if crate::lang::german() { MEDIA[i].2 } else { ENGLISH[i] }
}

/// The media files of a Popper media folder (e.g. PinUpMedia\SS with Wheel, PlayField, ...),
/// for each entry of MEDIA: file name without extension (lower case) -> files
pub struct MediaIndex {
    pub by_type: Vec<HashMap<String, Vec<PathBuf>>>,
    pub files: usize,
}

pub fn scan_media(dir: &Path) -> Result<MediaIndex, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    let (mut by_type, mut folders, mut files) = (Vec::new(), 0, 0);
    for (popper, ..) in MEDIA {
        let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(dir.join(popper)) {
            folders += 1;
            for e in rd.flatten() {
                if !e.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let p = e.path();
                let Some(stem) = p.file_stem() else { continue };
                files += 1;
                map.entry(stem.to_string_lossy().to_lowercase()).or_default().push(p);
            }
        }
        for v in map.values_mut() {
            v.sort();
        }
        by_type.push(map);
    }
    if folders == 0 {
        return Err(tr!("no media folders (Wheel, PlayField, BackGlass ...) found", "keine Medien-Ordner (Wheel, PlayField, BackGlass ...) gefunden").into());
    }
    Ok(MediaIndex { by_type, files })
}

/// A subfolder of 'dir' with one of 'names', in any case of letters
fn subdir(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).find(|e| names.iter().any(|n| e.file_name().to_string_lossy().eq_ignore_ascii_case(n))).map(|e| e.path())
}

/// Whether there is a file in 'dir' or below
fn has_files(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        match e.file_type() {
            Ok(t) if t.is_file() => return true,
            Ok(t) if t.is_dir() => subdirs.push(e.path()),
            _ => {}
        }
    }
    subdirs.iter().any(|d| has_files(d))
}

/// The subfolders of 'dir' that are not empty (Popper makes an empty PuP folder for every ROM):
/// lower case name -> name
fn folders(dir: Option<&Path>) -> HashMap<String, String> {
    dir.and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && has_files(&e.path()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .map(|n| (n.to_lowercase(), n))
                .collect()
        })
        .unwrap_or_default()
}

/// The PinMAME folder (VPinMAME) and what is in it: roms, nvram, altsound, altcolor
pub struct PinMame {
    pub dir: PathBuf,
    pub roms_dir: Option<PathBuf>,
    pub nvram_dir: Option<PathBuf>,
    pub altsound_dir: Option<PathBuf>,
    pub altcolor_dir: Option<PathBuf>,
    /// ROM names (lower case, without .zip)
    pub roms: std::collections::HashSet<String>,
    /// NVRAM names (lower case, without .nv)
    pub nvrams: std::collections::HashSet<String>,
    /// AltSound folders: lower case -> name
    pub altsound: HashMap<String, String>,
    /// AltColor folders: lower case -> (name, is Serum colorization)
    pub altcolor: HashMap<String, (String, bool)>,
    /// ROM aliases of VPMAlias.txt: alias (lower case) -> the ROM PinMAME runs instead
    pub aliases: HashMap<String, String>,
}

impl PinMame {
    /// The ROM PinMAME runs for 'rom': its alias target (also over several aliases), else 'rom' itself
    pub fn resolve(&self, rom: &str) -> String {
        let mut name = rom.to_string();
        for _ in 0..8 {
            match self.aliases.get(&name.to_lowercase()) {
                Some(target) if !target.eq_ignore_ascii_case(&name) => name = target.clone(),
                _ => break,
            }
        }
        name
    }
    /// The names to look for the files of 'rom': the ROM of its alias first, then 'rom' itself
    pub fn rom_names(&self, rom: &str) -> Vec<String> {
        let real = self.resolve(rom);
        if real.eq_ignore_ascii_case(rom) { vec![rom.to_string()] } else { vec![real, rom.to_string()] }
    }
    /// The name of the ROM zip of 'rom' that is in the roms folder (over its alias if it has one)
    pub fn rom_found(&self, rom: &str) -> Option<String> {
        self.rom_names(rom).into_iter().find(|n| self.roms.contains(&n.to_lowercase()))
    }
    pub fn rom_file(&self, rom: &str) -> Option<PathBuf> {
        Some(self.roms_dir.as_ref()?.join(format!("{rom}.zip")))
    }
    pub fn nvram_file(&self, rom: &str) -> Option<PathBuf> {
        Some(self.nvram_dir.as_ref()?.join(format!("{rom}.nv")))
    }
    /// The AltSound folder of a ROM
    pub fn altsound_of(&self, rom: &str) -> Option<(PathBuf, String)> {
        let name = self.altsound.get(&rom.to_lowercase())?;
        Some((self.altsound_dir.as_ref()?.join(name), name.clone()))
    }
    /// The AltColor folder of a ROM, and whether it is a Serum colorization
    pub fn altcolor_of(&self, rom: &str) -> Option<(PathBuf, String, bool)> {
        let (name, serum) = self.altcolor.get(&rom.to_lowercase())?;
        Some((self.altcolor_dir.as_ref()?.join(name), name.clone(), *serum))
    }
}

/// The PinMAME folder of a VPX 10.8 installation: VPinMAME beside the VPX exe
pub fn default_pinmame_dir(exe: &Path) -> Option<PathBuf> {
    subdir(exe.parent()?, &["VPinMAME"])
}

/// Reads the PinMAME folder: its subfolders roms (or rom), nvram, altsound and altcolor
pub fn scan_pinmame(dir: &Path) -> Result<PinMame, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    let roms_dir = subdir(dir, &["roms", "rom"]);
    let nvram_dir = subdir(dir, &["nvram"]);
    let altsound_dir = subdir(dir, &["altsound"]);
    let altcolor_dir = subdir(dir, &["altcolor"]);
    if roms_dir.is_none() && altsound_dir.is_none() && altcolor_dir.is_none() {
        return Err(trf!("{}: no subfolders roms, altsound or altcolor", "{}: keine Unterordner roms, altsound oder altcolor", dir.display()));
    }
    let names = |d: Option<&PathBuf>, ext: &str| -> std::collections::HashSet<String> {
        d.and_then(|d| std::fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).filter_map(|n| n.strip_suffix(ext).map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let roms = names(roms_dir.as_ref(), ".zip");
    let nvrams = names(nvram_dir.as_ref(), ".nv");
    let altsound = folders(altsound_dir.as_deref());
    // Serum colorizations (.cRZ, .cROM, .cROMc) go to serum/, the others (pin2dmd .pal/.vni/.pac) stay PinMAME's altcolor
    let altcolor = folders(altcolor_dir.as_deref())
        .into_iter()
        .map(|(k, name)| {
            let d = altcolor_dir.as_ref().map(|a| a.join(&name)).unwrap_or_default();
            let serum = std::fs::read_dir(&d)
                .map(|rd| rd.flatten().any(|e| e.path().extension().is_some_and(|x| ["crz", "crom", "cromc"].contains(&x.to_string_lossy().to_lowercase().as_str()))))
                .unwrap_or(false);
            (k, (name, serum))
        })
        .collect();
    let aliases = alias_file(dir).and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse_aliases(&t)).unwrap_or_default();
    Ok(PinMame { dir: dir.to_path_buf(), roms_dir, nvram_dir, altsound_dir, altcolor_dir, roms, nvrams, altsound, altcolor, aliases })
}

/// VPMAlias.txt in the PinMAME folder, in any case of letters
fn alias_file(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("VPMAlias.txt")).map(|e| e.path())
}

/// The lines "alias,rom" of VPMAlias.txt (comments start with # ; or //): alias (lower case) -> rom
pub fn parse_aliases(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        let Some((alias, rom)) = line.split_once(',') else { continue };
        let (alias, rom) = (alias.trim(), rom.split([',', '#', ';']).next().unwrap_or("").trim());
        if !alias.is_empty() && !rom.is_empty() {
            map.entry(alias.to_lowercase()).or_insert_with(|| rom.to_string());
        }
    }
    map
}

/// The PuP packs: the subfolders of PUPVideos, lower case -> name
pub struct PupIndex {
    pub dir: PathBuf,
    pub packs: HashMap<String, String>,
}

pub fn scan_pup(dir: &Path) -> Result<PupIndex, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    Ok(PupIndex { dir: dir.to_path_buf(), packs: folders(Some(dir)) })
}

/// All files below 'dir', with their path relative to it
pub fn walk(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(dir.join(&rel)) else { continue };
        for e in rd.flatten() {
            let r = rel.join(e.file_name());
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(r),
                Ok(t) if t.is_file() => out.push((e.path(), r)),
                _ => {}
            }
        }
    }
    out.sort();
    out
}
