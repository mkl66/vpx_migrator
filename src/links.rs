//! Which source table was migrated into which target folder, kept in a file.
//!
//! A folder can hold several tables. The first one migrated into it is its main table: the files
//! named after the folder (.directb2s, .info, frontend media) are its. The other tables get these
//! files named after their table file, so that updating one never overwrites the files of another.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub folder: PathBuf,
    /// The main table of the folder
    pub main: bool,
}

pub struct Links {
    file: Option<PathBuf>,
    /// source .vpx (lower case path) -> where it went
    by_source: HashMap<String, Link>,
    /// folder (lower case path) -> file name of its main table (lower case)
    mains: HashMap<String, String>,
}

pub fn key(p: &Path) -> String {
    p.display().to_string().to_lowercase()
}

/// The file name of a .vpx path, lower case
pub fn vpx_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

impl Links {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut by_source = HashMap::new();
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() == 3 {
                    by_source.insert(f[0].to_string(), Link { folder: PathBuf::from(f[1]), main: f[2] == "main" });
                }
            }
        }
        let mut l = Self { file, by_source, mains: HashMap::new() };
        l.index();
        l
    }

    fn index(&mut self) {
        self.mains = self.by_source.iter().filter(|(_, l)| l.main).map(|(s, l)| (key(&l.folder), vpx_name(Path::new(s)))).collect();
    }

    pub fn save(&self) {
        let Some(f) = &self.file else { return };
        let mut lines: Vec<String> = self.by_source.iter().map(|(s, l)| format!("{s}\t{}\t{}", l.folder.display(), if l.main { "main" } else { "side" })).collect();
        lines.sort();
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, lines.join("\n") + "\n");
    }

    pub fn get(&self, source_vpx: &Path) -> Option<&Link> {
        self.by_source.get(&key(source_vpx))
    }

    /// Notes where a table goes; returns what was noted before
    pub fn set(&mut self, source_vpx: &Path, link: Link) -> Option<Link> {
        let old = self.by_source.insert(key(source_vpx), link);
        self.index();
        self.save();
        old
    }

    /// Takes back a note (restores 'old')
    pub fn restore(&mut self, source_vpx: &Path, old: Option<Link>) {
        match old {
            Some(l) => self.by_source.insert(key(source_vpx), l),
            None => self.by_source.remove(&key(source_vpx)),
        };
        self.index();
        self.save();
    }

    /// The noted main table of a folder (file name, lower case)
    pub fn main_of(&self, folder: &Path) -> Option<&String> {
        self.mains.get(&key(folder))
    }

    /// Forgets the tables for which 'keep' is false
    pub fn retain(&mut self, keep: impl Fn(&Path, &Link) -> bool) {
        let before = self.by_source.len();
        self.by_source.retain(|s, l| keep(Path::new(s), l));
        if self.by_source.len() != before {
            self.index();
            self.save();
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_source.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_file() {
        let f = std::env::temp_dir().join(format!("vpx_migrator_links_{}.tsv", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let mut l = Links::load(Some(f.clone()));
        let src = std::env::temp_dir().join("T");
        let (a, b) = (src.join("AC-DC Premium.vpx"), src.join("AC-DC LE.vpx"));
        let (a, b) = (a.as_path(), b.as_path());
        let folder = std::env::temp_dir().join("tables").join("AC-DC");
        l.set(a, Link { folder: folder.clone(), main: true });
        let old = l.set(b, Link { folder: folder.clone(), main: false });
        assert_eq!(old, None);
        let upper = PathBuf::from(folder.to_string_lossy().to_uppercase());
        assert_eq!(l.main_of(&upper).map(|s| s.as_str()), Some("ac-dc premium.vpx"));
        // read again from the file
        let mut l2 = Links::load(Some(f.clone()));
        assert_eq!(l2.get(b), Some(&Link { folder: folder.clone(), main: false }));
        l2.restore(b, None);
        assert_eq!(l2.get(b), None);
        l2.retain(|_, _| false);
        assert_eq!(Links::load(Some(f.clone())).len(), 0);
        let _ = std::fs::remove_file(&f);
    }
}
