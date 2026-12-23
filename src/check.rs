//! The check of the target folder: folders without a table, tables whose ROM is not in their folder, and files
//! left behind. It only reads, and it also knows tables that did not come through this program.

use crate::{romsets, scan, script};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// The table will not run as it is; else only worth a look
    pub bad: bool,
    pub text: String,
}

/// A folder of the target with something to say about it
pub struct Folder {
    pub name: String,
    pub path: PathBuf,
    pub issues: Vec<Issue>,
}

/// Checks 'folders' (name, path, table files); 'done' counts them
pub fn check(folders: &[(String, PathBuf, Vec<String>)], cache: &mut script::Cache, size: impl Fn(u64) -> String, done: &AtomicUsize) -> Vec<Folder> {
    let mut places: HashMap<String, Vec<&str>> = HashMap::new();
    for (name, _, tables) in folders {
        for t in tables {
            places.entry(t.to_lowercase()).or_default().push(name);
        }
    }
    let mut out = Vec::new();
    for (name, path, tables) in folders {
        let mut issues = Vec::new();
        let files = scan::walk(path);
        if tables.is_empty() {
            // folders of VPX for all tables are no table folders
            if !scan::COMMON_FOLDERS.contains(&name.to_lowercase().as_str()) && !name.starts_with('.') {
                let bytes = files.iter().filter_map(|(f, _)| f.metadata().ok()).map(|m| m.len()).sum();
                issues.push(Issue { bad: false, text: if files.is_empty() { tr!("empty folder", "leerer Folder").into() } else { trf!("no table in it ({}, {})", "kein Tisch darin ({}, {})", crate::tree::files_text(files.len()), size(bytes)) } });
            }
        } else {
            for t in tables {
                table(&path.join(t), path, cache, &mut issues);
                let others: Vec<&str> = places[&t.to_lowercase()].iter().copied().filter(|p| p != name).collect();
                if !others.is_empty() {
                    issues.push(Issue { bad: false, text: trf!("{t} is also in: {}", "{t} liegt auch in: {}", others.join(", ")) });
                }
            }
            for f in strays(name, tables, &files) {
                issues.push(Issue { bad: false, text: trf!("belongs to no table of the folder: {f}", "gehört zu keinem Tisch des Folders: {f}") });
            }
        }
        for (_, rel) in files.iter().filter(|(f, _)| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("migrating"))) {
            issues.push(Issue { bad: false, text: trf!("left over from an interrupted copy: {}", "Rest einer abgebrochenen Kopie: {}", rel.display()) });
        }
        if !issues.is_empty() {
            issues.sort_by_key(|i| !i.bad);
            out.push(Folder { name: name.clone(), path: path.clone(), issues });
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    out
}

/// One table file and its ROM
fn table(vpx: &Path, folder: &Path, cache: &mut script::Cache, issues: &mut Vec<Issue>) {
    use std::io::Read;
    let file = vpx.file_name().unwrap_or_default().to_string_lossy();
    let mut start = [0u8; 4];
    let read = std::fs::File::open(vpx).and_then(|mut f| f.read_exact(&mut start));
    if read.is_err() || start != [0xd0, 0xcf, 0x11, 0xe0] {
        issues.push(Issue { bad: true, text: trf!("{file} is damaged or not complete", "{file} ist beschädigt oder unvollständig") });
        return;
    }
    // a script beside the table replaces the one in it
    let info = match std::fs::read(vpx.with_extension("vbs")) {
        Ok(text) => script::parse(&String::from_utf8_lossy(&text)),
        Err(_) => cache.get(vpx),
    };
    let Some(name) = info.rom.filter(|r| !r.is_empty()) else { return };
    let aliases = std::fs::read(folder.join(crate::alias::rel())).map(|t| scan::parse_aliases(&String::from_utf8_lossy(&t))).unwrap_or_default();
    let rom = aliases.get(&name.to_lowercase()).cloned().unwrap_or_else(|| name.clone());
    let key = rom.to_lowercase();
    // many tables without a ROM (EM, original) have a name of their own there
    if !romsets::known(&key) {
        return;
    }
    let dir = folder.join("pinmame").join("roms");
    let zips: HashSet<String> = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).filter_map(|n| n.strip_suffix(".zip").map(str::to_string)).collect())
        .unwrap_or_default();
    let found = romsets::find(&zips, |n| dir.join(format!("{n}.zip")));
    let needs = found.get(&key);
    if !zips.contains(&key) && !needs.is_some_and(|z| z.missing.is_empty() && z.files.iter().all(|(from, to)| from == to)) {
        let alias = if rom.eq_ignore_ascii_case(&name) { String::new() } else { format!(" (Alias {name})") };
        issues.push(Issue { bad: true, text: trf!("ROM {rom}.zip{alias} is not in pinmame/roms", "ROM {rom}.zip{alias} fehlt in pinmame/roms") });
        return;
    }
    for base in needs.into_iter().flat_map(|z| &z.missing) {
        issues.push(Issue { bad: true, text: trf!("base ROM {base}.zip is not in pinmame/roms ({rom}.zip needs it)", "Basis-ROM {base}.zip fehlt in pinmame/roms ({rom}.zip braucht es)") });
    }
}

/// The files named after a table that is not there any more: neither after the folder nor after one of its tables
fn strays(folder: &str, tables: &[String], files: &[(PathBuf, PathBuf)]) -> Vec<String> {
    let mut names: Vec<String> = tables.iter().map(|t| { let t = t.to_lowercase(); t.strip_suffix(".vpx").unwrap_or(&t).to_string() }).collect();
    names.push(folder.to_lowercase());
    let mut out: Vec<String> = files
        .iter()
        .filter(|(_, rel)| {
            let stem = rel.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            let ext = rel.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            match rel.parent().map(|p| p.to_string_lossy().to_lowercase()).as_deref() {
                Some("") => ["directb2s", "ini", "vbs", "info"].contains(&ext.as_str()) && !names.contains(&stem),
                Some("medias") => stem.strip_prefix('(').and_then(|s| s.split_once(") ")).is_some_and(|(_, name)| !names.iter().any(|n| n == name)),
                _ => false,
            }
        })
        .map(|(_, rel)| rel.display().to_string())
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table file with a script
    fn vpx(path: &Path, script: &str) {
        use std::io::Write;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut c = cfb::create(path).unwrap();
        c.create_storage("/GameStg").unwrap();
        let mut data = vec![4u8, 0, 0, 0];
        data.extend(b"CODE");
        data.extend((script.len() as i32).to_le_bytes());
        data.extend(script.as_bytes());
        c.create_stream("/GameStg/GameData").unwrap().write_all(&data).unwrap();
        c.flush().unwrap();
    }

    #[test]
    fn target_folders() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_check_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let w = |rel: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        let rom = |r: &str| format!("Const cGameName = \"{r}\"\r\n");
        // all is well: a ROM (its zip is not readable, but there), files of the folder and of the table
        vpx(&d.join("Good/Good v2.vpx"), &rom("taf_l7"));
        for f in ["pinmame/roms/TAF_L7.zip", "Good.directb2s", "Good v2.ini", "medias/(Wheel) Good.png", "pupvideos/x/old.ini"] {
            w(&format!("Good/{f}"));
        }
        // no ROM; an unknown name is not one; an alias leads to one that is not there
        vpx(&d.join("NoRom/NoRom.vpx"), &rom("taf_l7"));
        vpx(&d.join("Em/Em.vpx"), &rom("my_em_table_1970"));
        vpx(&d.join("Alias/Alias.vpx"), &rom("mytaf"));
        std::fs::create_dir_all(d.join("Alias/pinmame")).unwrap();
        std::fs::write(d.join("Alias/pinmame/alias.txt"), "MyTaf,taf_l7").unwrap();
        // the script beside the table counts
        vpx(&d.join("Vbs/Vbs.vpx"), &rom("taf_l7"));
        std::fs::write(d.join("Vbs/Vbs.vbs"), rom("none_at_all")).unwrap();
        // left behind, damaged, twice
        w("Old/Old v1.directb2s");
        w("Old/medias/(Wheel) Old v1.png");
        w("Old/big.mp4.migrating");
        w("Old/Old v2.vpx");
        vpx(&d.join("Twice/Em.vpx"), "");
        w("Rest/a.txt");
        std::fs::create_dir_all(d.join("Empty")).unwrap();
        w("music/a.mp3");

        let target = scan::scan_target(&d).unwrap();
        let folders: Vec<_> = target.folders.iter().map(|f| (f.name.clone(), f.path.clone(), f.tables.clone())).collect();
        let done = AtomicUsize::new(0);
        let result = check(&folders, &mut script::Cache::load(None), |b| b.to_string(), &done);
        assert_eq!(done.load(Ordering::Relaxed), folders.len());
        let of = |name: &str| result.iter().find(|f| f.name == name).map(|f| f.issues.iter().map(|i| i.bad).collect::<Vec<_>>()).unwrap_or_default();
        assert!(of("Good").is_empty(), "{:?}", result.iter().find(|f| f.name == "Good").map(|f| &f.issues));
        assert_eq!(of("NoRom"), [true]);
        assert_eq!(of("Alias"), [true]);
        assert!(of("Vbs").is_empty());
        assert_eq!(of("Em"), [false]);
        assert_eq!(of("Twice"), [false]);
        assert_eq!(of("Old"), [true, false, false, false]);
        assert_eq!((of("Rest"), of("Empty"), of("music")), (vec![false], vec![false], Vec::<bool>::new()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
