//! The ROM sets of PinMAME, and which zips of a collection have their files.
//!
//! - Split sets: the zip of a variant (antar2) often has only the files that differ from its base (antar), and PinMAME
//!   reads the others from the zip of the base. Some boards also have files that several games share (gts80s).
//! - Full sets: a zip with the files of many variants (sc_18). PinMAME only looks into zips with the name of the set or
//!   of its bases, so such a zip has to be copied with the name of the set (sc_18n11).
//!
//! 'assets/romsets.txt' is made from the game list of PinMAME. It has a line for each set: its name, its base, and the
//! checksums (CRC32) of all its files.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Set {
    base: Option<&'static str>,
    files: Vec<u32>,
}

fn sets() -> &'static HashMap<&'static str, Set> {
    static SETS: OnceLock<HashMap<&'static str, Set>> = OnceLock::new();
    SETS.get_or_init(|| {
        let lines = include_str!("../assets/romsets.txt").lines().filter(|l| !l.starts_with('#'));
        lines
            .filter_map(|l| {
                let mut words = l.split_ascii_whitespace();
                let (name, base) = (words.next()?, words.next()?);
                Some((name, Set { base: Some(base).filter(|b| *b != "-"), files: words.filter_map(|w| u32::from_str_radix(w, 16).ok()).collect() }))
            })
            .collect()
    })
}

/// Whether 'rom' (lower case) is a set of PinMAME
pub fn known(rom: &str) -> bool {
    sets().contains_key(rom)
}

/// The set 'rom' (lower case) is a variant of, over all steps; 'rom' itself if it is none
pub fn root(rom: &str) -> &str {
    let mut name = rom;
    for _ in 0..8 {
        match sets().get(name).and_then(|s| s.base) {
            Some(base) => name = base,
            None => break,
        }
    }
    name
}

/// The zips a ROM needs, if that is not just the zip with its name
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Zips {
    /// The zips to copy: the name in the collection, and the name PinMAME looks for
    pub files: Vec<(String, String)>,
    /// Base sets with files the ROM needs that are not there
    pub missing: Vec<String>,
}

/// Finds the zips for all sets of PinMAME in a folder with the zips 'names' (lower case, without .zip).
/// Sets that are there as a single zip with their own name, or not at all, are not in the result.
pub fn find(names: &HashSet<String>, zip: impl Fn(&str) -> PathBuf) -> HashMap<String, Zips> {
    let there: HashMap<&str, HashSet<u32>> = names.iter().filter_map(|n| Some((n.as_str(), checksums(&zip(n))?))).collect();
    let mut with: HashMap<u32, Vec<&str>> = HashMap::new();
    for (n, files) in &there {
        for c in files {
            with.entry(*c).or_default().push(n);
        }
    }
    let mut out = HashMap::new();
    for (&rom, set) in sets() {
        let own = there.get(rom);
        if own.is_none() && names.contains(rom) {
            continue; // not readable
        }
        let mut lacking: HashSet<u32> = set.files.iter().copied().filter(|c| own.is_none_or(|o| !o.contains(c))).collect();
        if lacking.is_empty() {
            continue;
        }
        let mut z = Zips::default();
        if own.is_some() {
            z.files.push((rom.into(), rom.into()));
        }
        // a base can have a base too
        let mut base = set.base;
        for _ in 0..8 {
            let Some(b) = base.filter(|_| !lacking.is_empty()) else { break };
            if let Some(files) = there.get(b) {
                let before = lacking.len();
                lacking.retain(|c| !files.contains(c));
                if lacking.len() < before {
                    z.files.push((b.into(), b.into()));
                }
            } else if !names.contains(b) {
                z.missing.push(b.into());
            }
            base = sets().get(b).and_then(|s| s.base);
        }
        z.missing.retain(|b| sets().get(b.as_str()).is_some_and(|s| s.files.iter().any(|c| lacking.contains(c))));
        if !lacking.is_empty() {
            // a full set with another name; it replaces the own zip only if that has nothing else (a patched ROM)
            let full = with.get(&set.files[0]).into_iter().flatten().filter(|n| {
                let files = &there[**n];
                set.files.iter().all(|c| files.contains(c)) && own.is_none_or(|o| o.is_subset(files))
            });
            match full.min_by_key(|n| (there[**n].len(), **n)) {
                Some(n) => z = Zips { files: vec![(n.to_string(), rom.into())], missing: Vec::new() },
                None if own.is_none() => continue,
                None => {}
            }
        }
        if z.files.len() > 1 || !z.missing.is_empty() || z.files.iter().any(|(from, _)| from != rom) {
            out.insert(rom.to_string(), z);
        }
    }
    out
}

/// The checksums (CRC32) of the files in a zip, from its directory at the end; none if it cannot be read
fn checksums(zip: &Path) -> Option<HashSet<u32>> {
    let mut f = std::fs::File::open(zip).ok()?;
    let len = f.metadata().ok()?.len();
    // the end record has 22 bytes and a comment of up to 65535
    let start = len.saturating_sub(22 + 0xffff);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).ok()?;
    let word = |b: &[u8], at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let short = |b: &[u8], at: usize| b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (count, size, offset) = (short(&tail, end + 10)?, word(&tail, end + 12)? as u64, word(&tail, end + 16)? as u64);
    if offset.checked_add(size)? > len {
        return None;
    }
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut dir = Vec::new();
    f.take(size).read_to_end(&mut dir).ok()?;
    let (mut out, mut at) = (HashSet::new(), 0);
    for _ in 0..count {
        if dir.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        out.insert(word(&dir, at + 16)?);
        at += 46 + short(&dir, at + 28)? + short(&dir, at + 30)? + short(&dir, at + 32)?;
    }
    Some(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A zip with empty entries of these checksums
    pub fn zip(crcs: &[u32]) -> Vec<u8> {
        let mut dir = Vec::new();
        for (i, c) in crcs.iter().enumerate() {
            let name = format!("{i}.bin");
            let mut e = vec![0u8; 46];
            e[..4].copy_from_slice(b"PK\x01\x02");
            e[16..20].copy_from_slice(&c.to_le_bytes());
            e[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            dir.extend(e);
            dir.extend(name.as_bytes());
        }
        let mut out = b"data".to_vec();
        let mut end = vec![0u8; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[10..12].copy_from_slice(&(crcs.len() as u16).to_le_bytes());
        end[12..16].copy_from_slice(&(dir.len() as u32).to_le_bytes());
        end[16..20].copy_from_slice(&(out.len() as u32).to_le_bytes());
        out.extend(dir);
        out.extend(end);
        out
    }

    #[test]
    fn split_and_full_sets() {
        assert!(sets().len() > 3000);
        assert_eq!(sets()["antar2"].base, Some("antar"));
        assert_eq!(sets()["antar"].base, None);
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_romsets_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // the zips for 'rom' in a folder with these zips
        let look = |rom: &str, zips: &[(&str, &[u32])]| {
            for (n, crcs) in zips {
                std::fs::write(d.join(format!("{n}.zip")), zip(crcs)).unwrap();
            }
            let names = zips.iter().map(|(n, _)| n.to_string()).collect();
            find(&names, |n| d.join(format!("{n}.zip"))).remove(rom)
        };
        let z = |files: &[(&str, &str)], missing: &[&str]| {
            Some(Zips { files: files.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), missing: missing.iter().map(|s| s.to_string()).collect() })
        };
        let antar: (&str, &[u32]) = ("antar", &[0xa6ce5667, 0xf6207f77, 0x2c954f1a, 0x6474b17f]);
        let split: (&str, &[u32]) = ("antar2", &[0x520eb401, 0x17ad38bf]);
        // split, without and with the base
        assert_eq!(look("antar2", &[split]), z(&[("antar2", "antar2")], &["antar"]));
        assert_eq!(look("antar2", &[split, antar]), z(&[("antar2", "antar2"), ("antar", "antar")], &[]));
        assert_eq!(look("antar", &[split, antar]), None);
        // the base alone is not enough
        assert_eq!(look("antar2", &[antar]), None);
        // complete: the base is not needed
        assert_eq!(look("antar2", &[("antar2", &[0x520eb401, 0x17ad38bf, 0xf6207f77, 0x2c954f1a]), antar]), None);
        // everything is in the zip of the base
        let merged: (&str, &[u32]) = ("antar", &[0xa6ce5667, 0xf6207f77, 0x2c954f1a, 0x6474b17f, 0x520eb401, 0x17ad38bf]);
        assert_eq!(look("antar2", &[merged]), z(&[("antar", "antar")], &[]));
        // a full set with a name PinMAME does not know is copied with the name of the ROM
        let full: (&str, &[u32]) = ("sc_18", &[0x1103f976, 0xaeb4b669, 0x4d5d5626, 0x2edf3aa8, 0x99e318e7, 0x9c8a23eb, 0x20e14c63]);
        assert_eq!(look("sc_18n11", &[full]), z(&[("sc_18", "sc_18n11")], &[]));
        assert_eq!(look("sc_18s11", &[full]), z(&[("sc_18", "sc_18s11")], &[]));
        assert_eq!(look("sc_18ns2", &[full]), None);
        // also in place of an incomplete zip, but not if that has a file of its own
        assert_eq!(look("sc_18n11", &[full, ("sc_18n11", &[0x4d5d5626])]), z(&[("sc_18", "sc_18n11")], &[]));
        assert_eq!(look("sc_18n11", &[full, ("sc_18n11", &[0x12345678])]), z(&[("sc_18n11", "sc_18n11")], &["sc_18s11"]));
        // not a zip
        std::fs::write(d.join("antar2.zip"), b"broken").unwrap();
        assert_eq!(checksums(&d.join("antar2.zip")), None);
        assert_eq!(find(&["antar2".to_string()].into(), |n| d.join(format!("{n}.zip"))), HashMap::new());
        let _ = std::fs::remove_dir_all(&d);
    }
}
