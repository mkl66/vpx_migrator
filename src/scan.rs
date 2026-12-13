//! Reading the source folder (old layout: all tables in one folder), the target folder
//! (new layout: one folder per table) and the PinUP Popper database.

use std::collections::{HashMap, HashSet};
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
    /// Every file that is copied
    pub fn files(&self) -> Vec<PathBuf> {
        let mut f = vec![self.vpx.clone()];
        f.extend(self.companions.iter().cloned());
        f
    }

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
    /// File names (lower case) of all .vpx files in the folders
    pub vpx_names: HashSet<String>,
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
    let mut vpx_names = HashSet::new();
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
            vpx_names.insert(t.to_lowercase());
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
    pub display: String,
    pub rom: String,
}

/// The games of the Popper database, by their file name without .vpx (lower case). Opened read only.
pub fn read_popper(db: &Path) -> Result<HashMap<String, PopperGame>, String> {
    use rusqlite::{Connection, OpenFlags};
    let err = |e: rusqlite::Error| format!("{}: {e}", db.display());
    let con = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
    let mut stmt = con.prepare("SELECT GameFileName, GameDisplay, ROM FROM Games").map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))
        .map_err(err)?;
    let mut games = HashMap::new();
    for (file, display, rom) in rows.flatten() {
        let Some(file) = file else { continue };
        let file = file.trim();
        let stem = if file.to_lowercase().ends_with(".vpx") { &file[..file.len() - 4] } else { file };
        games.insert(stem.to_lowercase(), PopperGame { display: display.unwrap_or_default().trim().to_string(), rom: rom.unwrap_or_default().trim().to_string() });
    }
    Ok(games)
}

/// A folder name made from a table name: no characters Windows forbids, no dot or blank at the end
pub fn folder_name(stem: &str) -> String {
    let name: String = stem.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c }).collect();
    let name = name.trim_end_matches(['.', ' ']).trim_start();
    if name.is_empty() { "_".into() } else { name.into() }
}
