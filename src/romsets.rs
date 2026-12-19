//! Split ROM sets: the zip of a variant (antar2) often has only the files that differ from its base (antar), and
//! PinMAME reads the others from the zip of the base. Some boards also have files that several games share (gts80s).
//! 'assets/romsets.txt' is made from the game list of PinMAME. It has a line for each set with a base: its name, its
//! base, and the checksums (CRC32) of those of its files that a base has too.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Set {
    base: &'static str,
    /// The checksums of the files a base has too
    shared: Vec<u32>,
}

fn sets() -> &'static HashMap<&'static str, Set> {
    static SETS: OnceLock<HashMap<&'static str, Set>> = OnceLock::new();
    SETS.get_or_init(|| {
        let lines = include_str!("../assets/romsets.txt").lines().filter(|l| !l.starts_with('#'));
        lines
            .filter_map(|l| {
                let mut words = l.split_ascii_whitespace();
                let (name, base) = (words.next()?, words.next()?);
                Some((name, Set { base, shared: words.filter_map(|w| u32::from_str_radix(w, 16).ok()).collect() }))
            })
            .collect()
    })
}

/// The base sets a ROM needs
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Bases {
    /// Those that are there
    pub found: Vec<String>,
    /// Those that are not there
    pub missing: Vec<String>,
}

/// The base sets that the zip of 'rom' (lower case) needs because it lacks files they have.
/// 'zip' gives the zip of a set, if it is there.
pub fn bases(rom: &str, zip: impl Fn(&str) -> Option<PathBuf>) -> Bases {
    let mut out = Bases::default();
    let Some(mut set) = sets().get(rom) else { return out };
    let Some(own) = zip(rom).and_then(|z| checksums(&z)) else { return out };
    let mut lacking: HashSet<u32> = set.shared.iter().copied().filter(|c| !own.contains(c)).collect();
    // a base can have a base too
    for _ in 0..8 {
        if lacking.is_empty() {
            break;
        }
        match zip(set.base) {
            Some(z) => {
                let there = checksums(&z).unwrap_or_default();
                let before = lacking.len();
                lacking.retain(|c| !there.contains(c));
                if lacking.len() < before {
                    out.found.push(set.base.to_string());
                }
            }
            None => out.missing.push(set.base.to_string()),
        }
        match sets().get(set.base) {
            Some(s) => set = s,
            None => break,
        }
    }
    // everything was found in the others
    if lacking.is_empty() {
        out.missing.clear();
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
    fn split_sets() {
        assert!(sets().len() > 1500);
        assert_eq!(sets()["antar2"].base, "antar");
        assert_eq!(sets()["antar2"].shared, [0x2c954f1a, 0xf6207f77]);
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_romsets_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let w = |n: &str, data: &[u8]| std::fs::write(d.join(format!("{n}.zip")), data).unwrap();
        let find = |n: &str| Some(d.join(format!("{n}.zip"))).filter(|p| p.exists());
        let b = |found: &[&str], missing: &[&str]| Bases { found: found.iter().map(|s| s.to_string()).collect(), missing: missing.iter().map(|s| s.to_string()).collect() };
        assert_eq!(bases("antar2", find), b(&[], &[]));
        // split, without and with the base
        w("antar2", &zip(&[0x520eb401, 0x17ad38bf]));
        assert_eq!(bases("antar2", find), b(&[], &["antar"]));
        w("antar", &zip(&[0xa6ce5667, 0xf6207f77, 0x2c954f1a, 0x6474b17f]));
        assert_eq!(bases("antar2", find), b(&["antar"], &[]));
        assert_eq!(bases("antar", find), b(&[], &[]));
        // complete: the base is not needed
        w("antar2", &zip(&[0x520eb401, 0x17ad38bf, 0xf6207f77, 0x2c954f1a]));
        assert_eq!(bases("antar2", find), b(&[], &[]));
        // not a zip
        w("antar2", b"broken");
        assert_eq!(bases("antar2", find), b(&[], &[]));
        assert_eq!(checksums(&d.join("antar2.zip")), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
