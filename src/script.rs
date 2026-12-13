//! What the script of a table tells: its ROM (cGameName) and the name of its PuP pack.
//!
//! The script is the CODE record of the stream GameStg/GameData of the .vpx (an OLE compound
//! file): [i32 4]["CODE"][i32 length][script]. Locked scripts are not readable; then nothing is known.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Default, Debug, PartialEq)]
pub struct ScriptInfo {
    /// cGameName, the ROM
    pub rom: Option<String>,
    /// Possible names of the PuP pack, best first
    pub pup: Vec<String>,
}

/// The script of a table, if it can be read
pub fn read_script(vpx: &Path) -> Option<String> {
    let mut comp = cfb::open(vpx).ok()?;
    let mut data = Vec::new();
    comp.open_stream("/GameStg/GameData").ok()?.read_to_end(&mut data).ok()?;
    let tag = [4u8, 0, 0, 0, b'C', b'O', b'D', b'E'];
    let at = data.windows(8).position(|w| w == tag)? + 8;
    let len = i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?).max(0) as usize;
    let bytes = data.get(at + 4..at + 4 + len)?;
    Some(match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    })
}

/// The string assigned to a name in a script line like `Const cGameName = "afm_113b"`
fn assignment(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let line = line.strip_prefix("Const ").or_else(|| line.strip_prefix("const ")).or_else(|| line.strip_prefix("CONST ")).unwrap_or(line).trim();
    let (name, rest) = line.split_once('=')?;
    let name = name.trim();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let value = quoted(rest)?;
    Some((name.to_lowercase(), value))
}

/// The first "..." in 's'
fn quoted(s: &str) -> Option<String> {
    let s = s.trim_start();
    let rest = s.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].trim().to_string())
}

pub fn parse(script: &str) -> ScriptInfo {
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut init_args: Vec<String> = Vec::new();
    for raw in script.lines() {
        // without a comment at the end
        let line = match raw.find('\'') {
            Some(i) if raw[..i].matches('"').count() % 2 == 0 => &raw[..i],
            _ => raw,
        };
        // statements joined with ':' (as in "Dim x : x = ...")
        for stmt in line.split(':') {
            if let Some((k, v)) = assignment(stmt) {
                if !v.is_empty() {
                    vars.entry(k).or_insert(v);
                }
            }
        }
        // PuPlayer.B2SInit "", "packname"   or   PuPlayer.B2SInit "", pGameName
        let lower = line.to_lowercase();
        if let Some(i) = lower.find("b2sinit") {
            let args = &line[i + 7..];
            if let Some((_, second)) = args.split_once(',') {
                let second = second.trim().trim_end_matches(')').trim();
                if let Some(q) = quoted(second) {
                    init_args.push(q);
                } else if !second.is_empty() {
                    init_args.push(format!("${}", second.to_lowercase()));
                }
            }
        }
    }
    let rom = vars.get("cgamename").cloned();
    let mut pup = Vec::new();
    let mut push = |v: Option<&String>| {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            if !pup.contains(v) {
                pup.push(v.clone());
            }
        }
    };
    for a in &init_args {
        match a.strip_prefix('$') {
            Some(var) => push(vars.get(var)),
            None => push(Some(a)),
        }
    }
    for name in ["cpuppack", "puppack", "cpuppackname", "puppackname", "pgamename", "cpupgamename"] {
        push(vars.get(name));
    }
    ScriptInfo { rom, pup }
}

/// The script information of tables, kept in a file so that unchanged tables are not read again
pub struct Cache {
    file: Option<PathBuf>,
    /// path -> (modified secs, size, info)
    entries: HashMap<String, (u64, u64, ScriptInfo)>,
}

fn stamp(p: &Path) -> Option<(u64, u64)> {
    let m = p.metadata().ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((t, m.len()))
}

impl Cache {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut entries = HashMap::new();
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 5 {
                    continue;
                }
                let (Ok(t), Ok(s)) = (f[1].parse(), f[2].parse()) else { continue };
                let rom = Some(f[3].to_string()).filter(|r| !r.is_empty());
                let pup = f[4].split('|').filter(|p| !p.is_empty()).map(str::to_string).collect();
                entries.insert(f[0].to_string(), (t, s, ScriptInfo { rom, pup }));
            }
        }
        Self { file, entries }
    }

    /// The information of a table: from the cache if the file is unchanged, else read
    pub fn get(&mut self, vpx: &Path) -> ScriptInfo {
        let key = vpx.display().to_string();
        let st = stamp(vpx);
        if let (Some((t, s)), Some((ct, cs, info))) = (st, self.entries.get(&key)) {
            if t == *ct && s == *cs {
                return info.clone();
            }
        }
        let info = read_script(vpx).map(|s| parse(&s)).unwrap_or_default();
        if let Some((t, s)) = st {
            self.entries.insert(key, (t, s, info.clone()));
        }
        info
    }

    pub fn save(&self) {
        let Some(f) = &self.file else { return };
        let mut text = String::new();
        for (k, (t, s, i)) in &self.entries {
            let clean = |v: &str| v.replace(['\t', '\n', '\r', '|'], " ");
            text += &format!("{k}\t{t}\t{s}\t{}\t{}\n", clean(i.rom.as_deref().unwrap_or("")), i.pup.iter().map(|p| clean(p)).collect::<Vec<_>>().join("|"));
        }
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_script() {
        let s = "Option Explicit\r\nConst cGameName = \"acd_170h\" ' the rom\r\nDim pGameName : pGameName = \"x\"\r\nConst cPuPPack = \"ACDC\"\r\nPuPlayer.B2SInit \"\", pGameName\r\n";
        let i = parse(s);
        assert_eq!(i.rom.as_deref(), Some("acd_170h"));
        // B2SInit names pGameName first, then the usual variables
        assert_eq!(i.pup, ["x", "ACDC"]);
        let s2 = "Const cGameName=\"afm_113b\"\nPuPlayer.B2SInit \"\", \"AFM_PuP\"\nPuPlayer.B2SInit \"\", cGameName\n";
        assert_eq!(parse(s2).pup, ["AFM_PuP", "afm_113b"]);
    }
}
