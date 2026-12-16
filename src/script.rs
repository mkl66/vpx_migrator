//! What the script of a table tells: its ROM (cGameName), the name of its PuP pack and the
//! folders beside the table it uses (the pictures, videos and fonts of FlexDMD / UltraDMD) and
//! the music it plays.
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
    /// Names in paths that may be folders beside the table (lower case), as "acdc.ultradmd";
    /// only those that are there count
    pub folders: Vec<String>,
    /// Names that may be folders or files in the music folder (lower case), as "aerosmith" or
    /// "comet.mp3"; only those that are there count
    pub music: Vec<String>,
    /// The first of them that PlayMusic really plays: missed if nothing is there
    pub plays: Option<String>,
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

/// A script line without the comment at its end
fn without_comment(raw: &str) -> &str {
    let mut in_string = false;
    for (i, c) in raw.char_indices() {
        match c {
            '"' => in_string = !in_string,
            '\'' if !in_string => return &raw[..i],
            _ => {}
        }
    }
    raw
}

/// CreateObject("FlexDMD.FlexDMD"), not a folder
const PROG_ID: &str = "flexdmd.flexdmd";

/// What is not known in a joined string
const UNKNOWN: char = '\0';

/// The strings of a line, joined ones as one: `curDir & "\" & TableName & ".UltraDMD"`.
/// Variables with a known text are replaced by it, others by UNKNOWN.
fn strings(line: &str, vars: &HashMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // the string being joined, and whether a '&' waits for its next part
    let (mut current, mut joining) = (None::<String>, false);
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let part = if c == '"' {
            // "" in a string is one quotation mark
            let (mut text, mut end, mut it) = (String::new(), rest.len(), rest.char_indices().skip(1).peekable());
            while let Some((i, c)) = it.next() {
                if c != '"' {
                    text.push(c);
                } else if it.peek().is_some_and(|(_, n)| *n == '"') {
                    text.push('"');
                    it.next();
                } else {
                    end = i + 1;
                    break;
                }
            }
            rest = &rest[end..];
            text
        } else if c.is_alphabetic() || c == '_' {
            let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            let name = rest[..end].to_lowercase();
            rest = &rest[end..];
            vars.get(&name).cloned().unwrap_or_else(|| UNKNOWN.to_string())
        } else {
            rest = &rest[c.len_utf8()..];
            if c == '&' {
                joining = true;
            } else if !c.is_whitespace() {
                out.extend(current.take());
                joining = false;
            }
            continue;
        };
        match &mut current {
            Some(t) if joining => t.push_str(&part),
            _ => out.extend(current.replace(part)),
        }
        joining = false;
    }
    out.extend(current);
    out
}

/// The names in the paths of a line that may be folders of FlexDMD / UltraDMD: those with "DMD" or
/// ".Flex" in them, and any name where the line is about a folder or a path
fn folder_names(line: &str, vars: &HashMap<String, String>, out: &mut Vec<String>) {
    let lower = line.to_lowercase();
    let about_folder = lower.contains("folder") || lower.contains("path");
    let mut texts = strings(line, vars);
    // InitUltraDMD cAssetsFolder, cGameName  (of VPX's core.vbs) appends .UltraDMD itself
    if let Some(i) = lower.find("initultradmd").filter(|_| lower.is_ascii()) {
        texts.extend(strings(&line[i + 12..], vars).first().map(|f| format!("{f}.UltraDMD")));
    }
    for text in texts {
        for name in text.split(['/', '\\']).map(|n| n.trim().to_lowercase()) {
            let named = name.contains("dmd") || name.ends_with(".flex");
            if possible_name(&name) && name != PROG_ID && (named || about_folder) && !out.contains(&name) {
                out.push(name);
            }
        }
    }
}

/// May this be the name of a file or a folder?
fn possible_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.len() <= 100 && !name.contains([UNKNOWN, ':', '*', '?', '"', '<', '>', '|', '\t'])
}

/// The folders and files of the music folder a line may be about: PlayMusic "Kiss/1.mp3" plays from
/// the folder "kiss", PlayMusic "comet.mp3" a single file, MusicDirectory("AG") asks for a folder
fn music_names(line: &str, vars: &HashMap<String, String>, info: &mut ScriptInfo) {
    let lower = line.to_lowercase();
    let about_music = lower.contains("music");
    for text in strings(line, vars) {
        let text = text.trim().replace('\\', "/").to_lowercase();
        let audio = [".mp3", ".ogg", ".wav", ".wma", ".flac", ".m4a"].iter().any(|e| text.ends_with(e));
        if !audio && !about_music {
            continue;
        }
        // of a whole path only what follows the music folder
        let path = match text.rfind("/music/") {
            Some(i) => &text[i + 7..],
            None => text.strip_prefix("music/").unwrap_or(&text),
        };
        // an unknown folder before it is the music folder itself: GetMusicFolder & "/Songs/"
        let Some(name) = path.split('/').map(str::trim).find(|n| !n.is_empty() && *n != "." && n.chars().any(|c| c != UNKNOWN)) else { continue };
        if !possible_name(name) {
            continue;
        }
        if !info.music.iter().any(|m| m == name) {
            info.music.push(name.to_string());
        }
        if audio && info.plays.is_none() && lower.contains("playmusic") {
            info.plays = Some(name.to_string());
        }
    }
}

pub fn parse(script: &str) -> ScriptInfo {
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut init_args: Vec<String> = Vec::new();
    for raw in script.lines() {
        let line = without_comment(raw);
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
    // when all variables are known
    let mut info = ScriptInfo { rom, pup, ..Default::default() };
    for raw in script.lines() {
        let line = without_comment(raw);
        let lower = line.to_lowercase();
        if line.contains(['"', '&']) || lower.contains("folder") {
            folder_names(line, &vars, &mut info.folders);
        }
        if line.contains('"') || lower.contains("music") {
            music_names(line, &vars, &mut info);
        }
    }
    info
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
                // up to 0.7 without the folders and the music: those tables are read again
                if f.len() < 8 {
                    continue;
                }
                let (Ok(t), Ok(s)) = (f[1].parse(), f[2].parse()) else { continue };
                let rom = Some(f[3].to_string()).filter(|r| !r.is_empty());
                let plays = Some(f[7].to_string()).filter(|p| !p.is_empty());
                let list = |t: &str| t.split('|').filter(|p| !p.is_empty()).map(str::to_string).collect();
                entries.insert(f[0].to_string(), (t, s, ScriptInfo { rom, pup: list(f[4]), folders: list(f[5]), music: list(f[6]), plays }));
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
            let list = |l: &[String]| l.iter().map(|p| clean(p)).collect::<Vec<_>>().join("|");
            text += &format!("{k}\t{t}\t{s}\t{}\t{}\t{}\t{}\t{}\n", clean(i.rom.as_deref().unwrap_or("")), list(&i.pup), list(&i.folders), list(&i.music), clean(i.plays.as_deref().unwrap_or("")));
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

    #[test]
    fn flexdmd_folders() {
        let has = |s: &str, f: &str| parse(s).folders.iter().any(|x| x == f);
        // the ways tables name their folder
        assert!(has("    .ProjectFolder = \"./BloodMachinesDMD/\"", "bloodmachinesdmd"));
        assert!(has("UltraDMD.SetProjectFolder curDir & \"\\America's Most Haunted.UltraDMD\"", "america's most haunted.ultradmd"));
        assert!(has("folderPath = \"\\acdc.UltraDMD\"", "acdc.ultradmd"));
        assert!(has("Dim Logo : Logo = \"Fireworks Mania.FlexDMD\\Images\\logo.png\"", "fireworks mania.flexdmd"));
        // put together, also when the name is set further down
        assert!(has("UltraDMD.SetProjectFolder curDir & \"\\\" & TableName & \".UltraDMD\"\r\nConst TableName = \"Metal Slug\" ' name", "metal slug.ultradmd"));
        assert!(has("Const cGameName = \"TheATeam\"\nFlexDMD.ProjectFolder = \"./\" & cGameName & \"/\"", "theateam"));
        assert!(has("Const cAssetsFolder=\"PinkFloyd\"\nInitUltraDMD cAssetsFolder,cGameName", "pinkfloyd.ultradmd"));
        // not: comments, unknown parts, names that are no folder
        assert!(!has("' .ProjectFolder = \"./OldDMD/\"", "olddmd"));
        assert!(parse("x = Something & \".UltraDMD\"").folders.is_empty());
        assert!(parse("Set FlexDMD = CreateObject(\"FlexDMD.FlexDMD\")").folders.is_empty());
        assert!(parse("PlayMusic \"Dante/Above Acheron.mp3\"").folders.is_empty());
        assert_eq!(strings("a \"say \"\"hi\"\"\" & \"!\", \"ä\"", &HashMap::new()), ["\0", "say \"hi\"!", "ä"]);
    }

    #[test]
    fn music() {
        let of = |s: &str| parse(s).music;
        assert_eq!(of("If n = 0 then PlayMusic \"Aerosmith/0.mp3\" End If\nPlayMusic\"Aerosmith\\1.mp3\":x=1"), ["aerosmith"]);
        assert_eq!(of("PlayMusic \"comet.mp3\", 0.5"), ["comet.mp3"]);
        assert_eq!(of("Song = \"Minions\\\" & n & \".mp3\"\nPlayMusic Song"), ["minions"]);
        assert_eq!(of("voDir = musicdirectory(\"AG\")"), ["ag"]);
        assert_eq!(of("rootPath = MusicDirectory &\"\\MFDOOM\""), ["mfdoom"]);
        assert_eq!(of("MusicDirectory = \"D:\\Visual Pinball\\Music\\Blood Machines OST\\\""), ["blood machines ost"]);
        assert_eq!(parse("PlayMusic \"Kiss/1.mp3\"").plays.as_deref(), Some("kiss"));
        // not: comments, sounds of the table, unknown names
        assert!(of("' PlayMusic \"Old/1.mp3\"").is_empty());
        assert!(of("PlaySound \"Kiss\"").is_empty());
        assert!(of("PlayMusic Prefix & \"1.mp3\"").is_empty());
    }

    #[test]
    fn cache_file() {
        let f = std::env::temp_dir().join(format!("vpx_migrator_scripts_{}.tsv", std::process::id()));
        let info = ScriptInfo { rom: Some("abc".into()), pup: vec!["p1".into(), "p2".into()], folders: vec!["a.ultradmd".into(), "b dmd".into()], music: vec!["kiss".into()], plays: Some("kiss".into()) };
        Cache { file: Some(f.clone()), entries: HashMap::from([("t.vpx".to_string(), (1, 2, info.clone()))]) }.save();
        assert_eq!(Cache::load(Some(f.clone())).entries.get("t.vpx"), Some(&(1, 2, info)));
        // a line of an older version is not used
        std::fs::write(&f, "t.vpx\t1\t2\tabc\tp1\tx.ultradmd\n").unwrap();
        assert!(Cache::load(Some(f.clone())).entries.is_empty());
        let _ = std::fs::remove_file(&f);
    }
}
