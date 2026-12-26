//! The .info file of a table (JSON, vpinball docs/FileLayout.md), which VPX 10.9 and its frontends share. What only
//! the databases of the old frontend and of VPin Studio knew goes into it:
//!
//! ```text
//! Info         what the table is: title, maker, year, authors ... (read by every frontend)
//! User         rating, favorite, plays, tags
//! VPX          written by VPX itself, never touched here
//! PinUP        everything Popper knows of the table (or "PinballX", "PinballY")
//! VPinStudio   everything VPin Studio knows of it, with the high scores and the entry of the VPS database
//! ```
//!
//! What a file says in Info and User stays; only gaps are filled. The sections of the databases follow the databases.

use crate::scan::{Game, maker_year};
use crate::studio::Studio;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a database knows of a table: its whole entry, and the parts of it that Info and User have a place for
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Facts {
    /// The number of the game in the database of Popper, which VPin Studio uses too
    pub id: Option<i64>,
    /// The name of the section, and the section
    pub section: &'static str,
    pub entry: Map<String, Value>,
    pub title: String,
    pub manufacturer: String,
    pub year: Option<i64>,
    pub kind: String,
    pub themes: Vec<String>,
    pub authors: Vec<String>,
    pub rom: String,
    pub description: String,
    pub ipdb: String,
    /// The table and its file in the VPS database
    pub vps: String,
    pub vps_file: String,
    /// 0 to 10
    pub rating: i64,
    pub favorite: bool,
    /// UTC, as 2026-12-24T14:05:00Z
    pub last_run: String,
    pub starts: i64,
    pub seconds: i64,
    pub tags: Vec<String>,
}

/// The .info to write for a table. It is only put together when it is written or compared
#[derive(Clone, Default)]
pub struct Work {
    /// Its place in the folder of the table
    pub rel: PathBuf,
    /// The .info beside the source table
    pub src: Option<PathBuf>,
    /// The file name of the table without .vpx
    pub stem: String,
    /// The ROM the script names
    pub rom: String,
    pub facts: Option<Arc<Facts>>,
    pub studio: Option<Arc<Studio>>,
}

impl Work {
    pub fn new(rel: PathBuf, src: Option<PathBuf>, stem: &str, rom: Option<&str>, game: Option<&Game>, studio: Option<&Arc<Studio>>) -> Self {
        Self { rel, src, stem: stem.into(), rom: rom.unwrap_or_default().into(), facts: game.and_then(|g| g.facts.clone()), studio: studio.cloned() }
    }

    /// Where the content comes from, for the list of files
    pub fn origin(&self) -> String {
        let mut from: Vec<&str> = Vec::new();
        if self.src.is_some() {
            from.push(".info");
        }
        from.extend(self.facts.as_ref().map(|f| f.section));
        if self.studio.as_ref().is_some_and(|s| s.of(self.facts.as_deref(), &self.stem).is_some()) {
            from.push("VPin Studio");
        }
        if from.is_empty() { tr!("file name", "Dateiname").into() } else { from.join(" + ") }
    }

    /// Writes the .info into 'folder'. One that is there keeps what it has. Returns whether something was written
    pub fn write(&self, folder: &Path) -> std::io::Result<bool> {
        let dst = folder.join(&self.rel);
        let there = match std::fs::read(&dst) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let source = self.src.as_ref().map(std::fs::read).transpose()?;
        let base = match &there {
            // not an .info: left alone, as VPX does it
            Some(b) => match parse(b) {
                Some(base) => base,
                None => return Ok(false),
            },
            None => Map::new(),
        };
        let bytes = match (&there, &source) {
            // one that cannot be read is copied as it is
            (None, Some(s)) if parse(s).is_none() => s.clone(),
            _ => {
                let new = self.content(base.clone(), source.as_deref().and_then(parse));
                if there.is_some() && new == base {
                    return Ok(false);
                }
                text(&new).into_bytes()
            }
        };
        if let Some(dir) = dst.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut name = dst.file_name().unwrap_or_default().to_os_string();
        name.push(".migrating");
        let tmp = dst.with_file_name(name);
        let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &dst));
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written.map(|()| true)
    }

    /// What the .info in 'folder' lacks, in words: only fields that are not there at all count. Values change with
    /// every game, and what the user or VPX changed there stays
    pub fn news(&self, folder: &Path) -> Option<String> {
        let name = self.rel.display();
        let bytes = match std::fs::read(folder.join(&self.rel)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(trf!("not migrated yet: {name}", "noch nicht migriert: {name}")),
            Err(_) => return None,
        };
        let there = parse(&bytes)?;
        let source = self.src.as_ref().and_then(|s| std::fs::read(s).ok()).and_then(|b| parse(&b));
        let new = self.content(there.clone(), source);
        let lacking: Vec<&str> = new
            .iter()
            .filter(|(k, v)| match (v.as_object(), there.get(*k)) {
                (_, None) => true,
                (Some(new), Some(Value::Object(old))) => new.keys().any(|k| !old.contains_key(k)),
                _ => false,
            })
            .map(|(k, _)| k.as_str())
            .collect();
        (!lacking.is_empty()).then(|| trf!("{name} lacks data ({})", "in {name} fehlen Daten ({})", lacking.join(", ")))
    }

    /// The .info 'base' (that of the target, or empty) with what the source file and the databases add
    pub fn content(&self, base: Map<String, Value>, source: Option<Map<String, Value>>) -> Map<String, Value> {
        let mut root = base;
        if let Some(s) = source {
            fill(&mut root, s);
        }
        let game = self.facts.as_deref();
        let studio = self.studio.as_ref().and_then(|s| s.of(game, &self.stem));

        // ---- Info ----
        let mut info = take(&mut root, "Info");
        let name = maker_year(&self.stem);
        let title = plain_title(&self.stem);
        let known = |k: &str| info.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        let ids: Vec<String> = [game.map(|g| &g.vps), studio.map(|s| &s.vps)].into_iter().flatten().filter(|v| !v.is_empty()).cloned().collect();
        let vps_db = self.studio.as_ref().map(|s| &s.vps);
        // the databases can disagree on the table of the VPS database, so the one whose name fits is taken
        let title_fits = |id: &String| vps_db.and_then(|v| v.get(id)).is_some_and(|v| alike(v.name(), &title));
        let vps = known("VPSId").or_else(|| ids.iter().find(|i| title_fits(i)).cloned()).or_else(|| game.map(|g| g.vps.clone()).filter(|v| !v.is_empty())).or_else(|| ids.first().cloned()).unwrap_or_default();
        let vps_entry = vps_db.and_then(|v| v.get(&vps));
        // a table that has another name is no source for the maker and the year
        let v = vps_entry.filter(|v| alike(v.name(), &title)).map(|v| v.facts()).unwrap_or_default();
        let text = |f: fn(&Facts) -> &String| [game, studio, Some(&v)].into_iter().flatten().map(f).find(|s| !s.is_empty()).cloned().unwrap_or_default();
        let list = |f: fn(&Facts) -> &Vec<String>| [game, studio, Some(&v)].into_iter().flatten().map(f).find(|l| !l.is_empty()).cloned().unwrap_or_default();
        let (maker, year) = name.map(|(m, y)| (m, Some(y as i64))).unwrap_or_default();
        let first = |list: [&str; 3]| list.into_iter().find(|s| !s.is_empty()).unwrap_or_default().to_string();
        put(&mut info, "IPDBId", first([game.map_or("", |g| &g.ipdb), &v.ipdb, ""]));
        put(&mut info, "Title", first([game.map_or("", |g| &g.title), &title, &self.stem]));
        put(&mut info, "Manufacturer", first([game.map_or("", |g| &g.manufacturer), &maker, &v.manufacturer]));
        put(&mut info, "Year", game.and_then(|g| g.year).or(year).or(v.year));
        put(&mut info, "Type", text(|f| &f.kind));
        put(&mut info, "Themes", list(|f| &f.themes));
        put(&mut info, "VPSId", vps.clone());
        // those of the file of this table, not of all versions
        let files = [game.map(|g| g.vps_file.as_str()), studio.map(|s| s.vps_file.as_str())];
        let file = vps_entry.and_then(|v| files.into_iter().flatten().find_map(|id| v.file(id)));
        let mut authors = list(|f| &f.authors);
        if authors.is_empty() {
            authors = file.map(|f| strings(f.get("authors"))).unwrap_or_default();
        }
        put(&mut info, "Authors", authors);
        put(&mut info, "Rom", first([&text(|f| &f.rom), &self.rom, ""]));
        put(&mut info, "Description", text(|f| &f.description));
        root.insert("Info".into(), Value::Object(info));

        // ---- User ----
        let mut user = take(&mut root, "User");
        if let Some(g) = game {
            put(&mut user, "Rating", Some(g.rating).filter(|r| *r > 0).or(studio.map(|s| s.rating)));
            put(&mut user, "Favorite", g.favorite as i64);
            put(&mut user, "LastRun", g.last_run.clone());
            put(&mut user, "StartCount", g.starts);
            put(&mut user, "RunTime", g.seconds);
        } else if let Some(s) = studio {
            put(&mut user, "Rating", s.rating);
        }
        let mut tags = strings(user.get("Tags"));
        let had = tags.len();
        for t in game.into_iter().flat_map(|g| &g.tags) {
            if !tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                tags.push(t.clone());
            }
        }
        if tags.len() > had {
            user.insert("Tags".into(), tags.into());
        }
        if !user.is_empty() {
            root.insert("User".into(), Value::Object(user));
        }

        // ---- the databases ----
        for f in [game, studio].into_iter().flatten() {
            let mut section = take(&mut root, f.section);
            for (k, v) in &f.entry {
                section.insert(k.clone(), v.clone());
            }
            if f.section == crate::studio::SECTION {
                if let Some(e) = vps_entry {
                    section.insert("VPS".into(), Value::Object(e.section(file)));
                }
            }
            root.insert(f.section.into(), Value::Object(section));
        }
        root
    }
}

/// The object of an .info; None when it is none. An empty file is an empty one
pub fn parse(bytes: &[u8]) -> Option<Map<String, Value>> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Some(Map::new());
    }
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// Indented with tabs, as VPX writes it
fn text(m: &Map<String, Value>) -> String {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut s = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"\t"));
    let _ = m.serialize(&mut s);
    String::from_utf8(out).unwrap_or_default()
}

/// Nothing is said: null, empty, 0, false
fn blank(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::Bool(true)) => false,
    }
}

/// Sets a field that says nothing yet, if there is something to say
pub fn put(m: &mut Map<String, Value>, key: &str, v: impl Into<Value>) {
    let v = v.into();
    if blank(m.get(key)) && !blank(Some(&v)) {
        m.insert(key.into(), v);
    }
}

/// Adds what 'm' does not have, also in the objects in it
fn fill(m: &mut Map<String, Value>, from: Map<String, Value>) {
    for (k, v) in from {
        match (m.get_mut(&k), v) {
            (None, v) => {
                m.insert(k, v);
            }
            (Some(Value::Object(old)), Value::Object(new)) => fill(old, new),
            (Some(old), v) if blank(Some(old)) => *old = v,
            _ => {}
        }
    }
}

/// The section of that name; it keeps its place in the file when it is put back
fn take(root: &mut Map<String, Value>, name: &str) -> Map<String, Value> {
    match root.get_mut(name) {
        Some(Value::Object(m)) => std::mem::take(m),
        _ => Map::new(),
    }
}

pub fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// The parts of a text between 'separators', without empty ones
pub fn split(text: &str, separators: &[&str]) -> Vec<String> {
    let mut parts = vec![text.to_string()];
    for s in separators {
        parts = parts.iter().flat_map(|p| p.split(s).map(str::to_string)).collect();
    }
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// "AC-DC (Premium) (Stern 2012)" -> "AC-DC (Premium)": without the bracket that has the year
pub fn plain_title(name: &str) -> String {
    let mut at = 0;
    while let Some(open) = name[at..].find(['(', '[']).map(|i| i + at) {
        let end = name[open..].find([')', ']']).map_or(name.len(), |i| open + i);
        let year = name[open + 1..end].split(|c: char| !c.is_ascii_digit()).any(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20")));
        if year && !name[..open].trim().is_empty() {
            return name[..open].trim().to_string();
        }
        at = end.max(open + 1);
    }
    name.trim().to_string()
}

/// Whether two titles mean the same game, one of them perhaps with an addition
fn alike(a: &str, b: &str) -> bool {
    let key = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").collect::<String>();
    let (a, b) = (key(a), key(b));
    let (short, long) = if a.len() < b.len() { (&a, &b) } else { (&b, &a) };
    a == b || (short.chars().count() >= 4 && long.contains(short.as_str()))
}

/// A year, if it is one
pub fn year(text: &str) -> Option<i64> {
    text.trim().parse().ok().filter(|y| (1800..2200).contains(y))
}

/// The number of a machine in the IPDB, if it is one ("4032", not "og1")
pub fn ipdb(text: &str) -> String {
    let t = text.trim();
    if t.bytes().all(|b| b.is_ascii_digit()) && t.trim_start_matches('0') != "" { t.into() } else { String::new() }
}

/// A time in seconds since 1970 as 2026-12-24T14:05:00Z
pub fn iso(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // days since 1970 -> date (H. Hinnant, civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn texts() {
        assert_eq!(plain_title("AC-DC (Premium) (Stern 2012)"), "AC-DC (Premium)");
        assert_eq!(plain_title("Dr. Dude (Bally 1990) v2"), "Dr. Dude");
        assert_eq!(plain_title("Fire! [Williams, 1987]"), "Fire!");
        assert_eq!(plain_title("(1984)"), "(1984)");
        assert_eq!(plain_title("Ä (offen"), "Ä (offen");
        assert_eq!((iso(0), iso(1_798_293_900)), ("1970-01-01T00:00:00Z".into(), "2026-12-26T14:05:00Z".into()));
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!((ipdb("4032"), ipdb("og1"), ipdb("0"), ipdb("")), ("4032".into(), String::new(), String::new(), String::new()));
        assert_eq!((year("1990"), year("19981982"), year("0")), (Some(1990), None, None));
        assert!(alike("The Blues Brothers", "Blues Brothers") && alike("Bounty Hunter", "Star Wars - Bounty Hunter"));
        assert!(!alike("Conan", "Golden Axe") && !alike("X", "Xenon"));
        assert_eq!(split("Sports - Water, Fishing", &[",", " - "]), ["Sports", "Water", "Fishing"]);
    }

    #[test]
    fn new_and_there() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_info_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let read = |n: &str| parse(&std::fs::read(d.join(n)).unwrap()).unwrap();

        // no database at all: what the file name and the script tell
        let mut w = Work { rel: "Dr. Dude.info".into(), stem: "Dr. Dude (Bally 1990)".into(), rom: "dd_p7".into(), ..Default::default() };
        assert!(w.news(&d).is_some());
        assert!(w.write(&d).unwrap());
        assert_eq!(Value::Object(read("Dr. Dude.info")), json!({"Info": {"Title": "Dr. Dude", "Manufacturer": "Bally", "Year": 1990, "Rom": "dd_p7"}}));
        assert_eq!(w.news(&d), None);
        assert!(!w.write(&d).unwrap());

        // the database fills the gaps; what VPX and the user wrote stays
        std::fs::write(d.join("Dr. Dude.info"), "\u{feff}{\"VPX\": {\"RunCount\": 3}, \"Mine\": [1], \"Info\": {\"Title\": \"Doctor\", \"Year\": 0, \"Authors\": []}, \"User\": {\"Rating\": 7, \"Favorite\": false, \"Tags\": [\"vr\"]}}").unwrap();
        let entry = map(json!({"GameID": 5, "NumberPlays": 12}));
        w.facts = Some(Arc::new(Facts { section: "PinUP", entry, title: "Dr. Dude".into(), year: Some(1991), authors: vec!["A".into()], rating: 4, favorite: true, starts: 12, tags: vec!["VR".into(), "Fav".into()], ..Default::default() }));
        assert_eq!(w.news(&d).unwrap(), "in Dr. Dude.info fehlen Daten (Info, User, PinUP)");
        assert!(w.write(&d).unwrap());
        let i = read("Dr. Dude.info");
        assert_eq!(i.keys().collect::<Vec<_>>(), ["VPX", "Mine", "Info", "User", "PinUP"]);
        assert_eq!(i["VPX"], json!({"RunCount": 3}));
        assert_eq!(i["Info"], json!({"Title": "Doctor", "Year": 1991, "Authors": ["A"], "Manufacturer": "Bally", "Rom": "dd_p7"}));
        assert_eq!(i["User"], json!({"Rating": 7, "Favorite": 1, "Tags": ["vr", "Fav"], "StartCount": 12}));
        assert_eq!(i["PinUP"], json!({"GameID": 5, "NumberPlays": 12}));
        assert_eq!(w.news(&d), None);

        // another value is no news, but it is written with the next update; the file beside the source adds what it has
        let mut f = (**w.facts.as_ref().unwrap()).clone();
        f.entry["NumberPlays"] = 13.into();
        w.facts = Some(Arc::new(f));
        assert_eq!(w.news(&d), None);
        w.src = Some(d.join("source.info"));
        std::fs::write(d.join("source.info"), "{\"Info\": {\"Title\": \"Old\", \"Description\": \"text\"}, \"VPX\": {\"RunCount\": 1, \"RunTime\": 9}}").unwrap();
        assert!(w.news(&d).is_some());
        assert!(w.write(&d).unwrap());
        let i = read("Dr. Dude.info");
        assert_eq!((&i["VPX"], &i["PinUP"]["NumberPlays"], &i["Info"]["Title"], &i["Info"]["Description"]), (&json!({"RunCount": 3, "RunTime": 9}), &json!(13), &json!("Doctor"), &json!("text")));

        // a file that is no JSON: copied as it is, and left alone in the target
        std::fs::write(d.join("source.info"), "broken").unwrap();
        w.rel = "x.info".into();
        assert!(w.write(&d).unwrap());
        assert_eq!(std::fs::read(d.join("x.info")).unwrap(), b"broken");
        assert!(!w.write(&d).unwrap());
        assert_eq!(w.news(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
