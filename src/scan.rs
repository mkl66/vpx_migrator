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
}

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
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(stem) = path.file_stem() else { continue };
        groups.entry(stem.to_string_lossy().to_lowercase()).or_default().push((path, meta.len()));
    }
    let mut tables = Vec::new();
    for files in groups.into_values() {
        let Some((vpx, _)) = files.iter().find(|(p, _)| is_vpx(p)) else { continue };
        let vpx = vpx.clone();
        let stem = vpx.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let size = files.iter().map(|(_, s)| s).sum();
        let companions = files.into_iter().map(|(p, _)| p).filter(|p| *p != vpx).collect();
        tables.push(SourceTable { stem, vpx, companions, size });
    }
    tables.sort_by_cached_key(|t| sort_key(&t.stem));
    Ok(tables)
}

/// The subfolders of 'dir' and the tables in them
pub fn scan_target(dir: &Path) -> Result<Target, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut folders = Vec::new();
    let mut vpx_names = HashMap::new();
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
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        folders.push(TargetFolder { name, path, tables });
    }
    folders.sort_by_cached_key(|f| sort_key(&f.name));
    Ok(Target { folders, vpx_names })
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

/// The media files of a Popper media folder (e.g. PinUpMedia\SS with Wheel, PlayField, ...),
/// for each entry of MEDIA: file name without extension (lower case) -> files
pub struct MediaIndex {
    pub by_type: Vec<HashMap<String, Vec<PathBuf>>>,
    pub files: usize,
}

pub fn scan_media(dir: &Path) -> Result<MediaIndex, String> {
    if !dir.is_dir() {
        return Err(format!("{}: Ordner nicht gefunden", dir.display()));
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
        return Err("keine Medien-Ordner (Wheel, PlayField, BackGlass ...) gefunden".into());
    }
    Ok(MediaIndex { by_type, files })
}

/// The ROM folder (VPinMAME\roms) and the NVRAM folder beside it, and what is in them
pub struct PinMame {
    pub roms_dir: PathBuf,
    pub nvram_dir: PathBuf,
    /// ROM names (lower case, without .zip)
    pub roms: std::collections::HashSet<String>,
    /// NVRAM names (lower case, without .nv)
    pub nvrams: std::collections::HashSet<String>,
}

impl PinMame {
    pub fn rom_file(&self, rom: &str) -> PathBuf {
        self.roms_dir.join(format!("{rom}.zip"))
    }
    pub fn nvram_file(&self, rom: &str) -> PathBuf {
        self.nvram_dir.join(format!("{rom}.nv"))
    }
}

/// The ROM folder of a VPX 10.8 installation: VPinMAME\roms beside the VPX exe
pub fn default_rom_dir(exe: &Path) -> Option<PathBuf> {
    let base = exe.parent()?;
    ["VPinMAME", "VPinMame", "vpinmame"].iter().map(|n| base.join(n).join("roms")).find(|d| d.is_dir())
}

/// Reads the ROM folder and the "nvram" folder beside it
pub fn scan_pinmame(roms_dir: &Path) -> Result<PinMame, String> {
    if !roms_dir.is_dir() {
        return Err(format!("{}: Ordner nicht gefunden", roms_dir.display()));
    }
    let nvram_dir = roms_dir.parent().map(|p| p.join("nvram")).unwrap_or_default();
    let names = |dir: &Path, ext: &str| -> std::collections::HashSet<String> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_lowercase())
                    .filter_map(|n| n.strip_suffix(ext).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    let roms = names(roms_dir, ".zip");
    let nvrams = names(&nvram_dir, ".nv");
    Ok(PinMame { roms_dir: roms_dir.to_path_buf(), nvram_dir, roms, nvrams })
}
