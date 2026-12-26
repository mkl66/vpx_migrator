//! What PinballX and PinballY keep beside their XML lists: plays, favorites and, in PinballY, ratings and categories.
//! PinballX: Databases/Statistics.ini; PinballY: GameStats.csv in its folder. Only read.

use crate::info::{Facts, put, split};
use crate::scan::decode;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The statistics of a frontend: name of a game (lower case) -> its fields
#[derive(Default)]
pub struct Stats {
    games: HashMap<String, Vec<(String, String)>>,
    pub pinbally: bool,
}

/// Finds the statistics for the XML list 'db' (<frontend>/Databases/<system>/<list>.xml)
pub fn read(db: &Path) -> Stats {
    let system = db.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let above: Vec<PathBuf> = db.ancestors().skip(2).take(3).map(Path::to_path_buf).collect();
    let text = |p: PathBuf| std::fs::read(p).ok().map(|b| decode(&b));
    if let Some(t) = above.iter().find_map(|d| text(d.join("GameStats.csv"))) {
        return Stats { games: pinbally(&t, &system), pinbally: true };
    }
    let pinbally = above.iter().any(|d| d.join("PinballY.exe").is_file());
    let games = above.iter().find_map(|d| text(d.join("Statistics.ini"))).map(|t| pinballx(&t)).unwrap_or_default();
    Stats { games, pinbally }
}

/// The sections of the .ini, by their "description"
fn pinballx(text: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut out = HashMap::new();
    for section in text.split("\n[") {
        let fields: Vec<(String, String)> = section.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).filter(|(_, v)| !v.is_empty()).collect();
        if let Some((_, name)) = fields.iter().find(|(k, _)| k.eq_ignore_ascii_case("description")) {
            out.insert(name.to_lowercase(), fields);
        }
    }
    out
}

/// The rows of the .csv, by "Title (Maker Year)" without the name of the system behind it; those of 'system' go first
fn pinbally(text: &str, system: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut rows = csv(text).into_iter();
    let head = rows.next().unwrap_or_default();
    let mut out: HashMap<String, (bool, Vec<(String, String)>)> = HashMap::new();
    for row in rows {
        let fields: Vec<(String, String)> = head.iter().cloned().zip(row).filter(|(_, v)| !v.trim().is_empty()).collect();
        let Some(id) = fields.iter().find(|(k, _)| k == "Game").map(|(_, v)| v.to_lowercase()) else { continue };
        let own = id.ends_with(&format!(".{system}"));
        let name = if own { &id[..id.len() - system.len() - 1] } else { id.rsplit_once('.').map_or(id.as_str(), |(n, _)| n) };
        if own || !out.contains_key(name) {
            out.insert(name.to_string(), (own, fields));
        }
    }
    out.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// "22/04/2024 17:52:12" or "22.04.2024 17:52:12", the local time of this computer, in UTC
fn local(text: &str) -> Option<String> {
    let n: Vec<u32> = text.split(['/', '.', ' ', ':']).filter_map(|p| p.parse().ok()).collect();
    let [d, m, y, h, min, s] = n[..] else { return None };
    let time = format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}");
    rusqlite::Connection::open_in_memory().ok()?.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'utc')", [time], |r| r.get(0)).ok()
}

/// "20240422175212", which PinballY writes in UTC
fn utc(text: &str) -> Option<String> {
    let t = text.trim();
    let valid = t.len() == 14 && t.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| format!("{}-{}-{}T{}:{}:{}Z", &t[..4], &t[4..6], &t[6..8], &t[8..10], &t[10..12], &t[12..]))
}

/// The number of stars (0 to 5, also halves) as a rating from 0 to 10
pub fn rating(stars: &str) -> i64 {
    stars.trim().replace(',', ".").parse::<f64>().map_or(0, |s| (s * 2.0).round().clamp(0.0, 10.0) as i64)
}

pub fn yes(text: &str) -> bool {
    ["yes", "true", "1", "y"].contains(&text.trim().to_lowercase().as_str())
}

impl Stats {
    /// Adds the statistics of the game that has one of these names
    pub fn add(&self, facts: &mut Facts, names: [&str; 2]) {
        let Some(fields) = names.iter().find_map(|n| self.games.get(&n.to_lowercase())) else { return };
        for (k, v) in fields {
            match k.to_lowercase().as_str() {
                "lastplayed" => facts.last_run = local(v).unwrap_or_default(),
                "last played" => facts.last_run = utc(v).unwrap_or_default(),
                "timesplayed" | "play count" => facts.starts = v.parse().unwrap_or(0),
                "secondsplayed" | "play time" => facts.seconds = v.parse().unwrap_or(0),
                "favorite" | "is favorite" => facts.favorite = yes(v),
                "rating" if rating(v) > 0 => facts.rating = rating(v),
                "categories" => facts.tags.extend(csv(v).into_iter().flatten().flat_map(|c| split(&c, &[]))),
                _ => {}
            }
            // the entry of the list goes first; the name of the game is there already
            if !["game", "description"].contains(&k.to_lowercase().as_str()) {
                put(&mut facts.entry, k, v.as_str());
            }
        }
    }
}

/// The value of a field of the XML list: a number, if it is written as one
pub fn field(text: &str) -> Value {
    match text.parse::<i64>() {
        Ok(n) if n.to_string() == text => n.into(),
        _ => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_stats_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("PX/Databases/Visual Pinball/Visual Pinball.xml");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        std::fs::write(d.join("PX/Databases/Statistics.ini"), "[VisualPinball_24_Stern_2009]\r\nsecondsplayed=70\r\nlastplayed=22/04/2024 17:52:12\r\ndescription=24 (Stern 2009)\r\nrom\r\ntimesplayed=2\r\nfavorite=True\r\n[Other]\r\ntimesplayed=9\r\n").unwrap();
        let s = read(&db);
        assert!(!s.pinbally);
        let mut f = Facts::default();
        s.add(&mut f, ["x", "24 (STERN 2009)"]);
        assert_eq!((f.starts, f.seconds, f.favorite), (2, 70, true));
        assert!(f.last_run.starts_with("2024-04-22T") && f.last_run.ends_with(":52:12Z"), "{}", f.last_run);
        assert_eq!(f.entry.keys().collect::<Vec<_>>(), ["secondsplayed", "lastplayed", "timesplayed", "favorite"]);

        let db = d.join("PY/Databases/Visual Pinball X/Visual Pinball X.xml");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let csv = "Game,Last Played,Play Count,Play Time,Is Favorite,Rating,Categories\r\n24 (Stern 2009).Future Pinball,,8,1,,,\r\n24 (Stern 2009).Visual Pinball X,20240422175212,3,90,Yes,3.5,\"Mine,\"\"Best, of all\"\"\"\r\n";
        let utf16: Vec<u8> = std::iter::once(0xfeffu16).chain(csv.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        std::fs::write(d.join("PY/GameStats.csv"), utf16).unwrap();
        let s = read(&db);
        assert!(s.pinbally);
        let mut f = Facts::default();
        s.add(&mut f, ["24 (Stern 2009)", ""]);
        assert_eq!((f.starts, f.seconds, f.favorite, f.rating, f.last_run.as_str(), f.tags.join("|").as_str()), (3, 90, true, 7, "2024-04-22T17:52:12Z", "Mine|Best, of all"));
        assert_eq!((rating("0"), rating("4,5"), rating("9"), rating("x")), (0, 9, 10, 0));
        assert_eq!((field("12"), field("012"), field("a")), (12.into(), "012".into(), "a".into()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
