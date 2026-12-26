//! The installation of VPin Studio: its database (resources/vpin-studio.db) and its copy of the Virtual Pinball
//! Spreadsheet (resources/vpsdb.json). Only read.

use crate::info::{self, Facts, strings};
use crate::popper::{number, open, rows, string};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The section of the .info
pub const SECTION: &str = "VPinStudio";

/// Columns that only matter inside VPin Studio: its numbers and templates, and what it finds out by itself
const INTERNAL: [&str; 11] = ["id", "pupId", "eventLog", "updates", "templateId", "wheelTemplateId", "instructionCardTemplateId", "foundControllerStop", "foundTableExit", "scriptHints", "assets"];

#[derive(Default)]
pub struct Studio {
    /// By the number of the game: with Popper that of its database, else one of its own
    games: HashMap<i64, Facts>,
    /// File name without .vpx (lower case) -> number, only without Popper
    files: HashMap<String, i64>,
    pub vps: Vps,
}

impl Studio {
    pub fn len(&self) -> usize {
        self.games.len()
    }

    /// What it knows of a table
    pub fn of(&self, game: Option<&Facts>, stem: &str) -> Option<&Facts> {
        let id = game.and_then(|g| g.id).or_else(|| self.files.get(&stem.to_lowercase()).copied())?;
        self.games.get(&id)
    }
}

/// The folder with the database: 'dir' is the installation, or already its folder resources
fn resources(dir: &Path) -> Option<PathBuf> {
    [dir.join("resources"), dir.to_path_buf()].into_iter().find(|d| d.join("vpin-studio.db").is_file())
}

/// Reads the installation in 'dir'
pub fn read(dir: &Path) -> Result<Studio, String> {
    let Some(dir) = resources(dir) else { return Err(tr!("no vpin-studio.db in it", "keine vpin-studio.db darin").into()) };
    let db = dir.join("vpin-studio.db");
    let err = |e: rusqlite::Error| format!("{}: {e}", db.display());
    // the database keeps a journal beside it, which cannot be used in a folder that is write protected
    let readable = |c: &Connection| c.query_row("SELECT count(*) FROM GameDetails", [], |_| Ok(()));
    let con = match open(&db).and_then(|c| readable(&c).map(|()| c)) {
        Ok(c) => c,
        Err(_) => {
            let path = db.display().to_string().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
            let root = if path.starts_with('/') { "" } else { "/" };
            let c = Connection::open_with_flags(format!("file:{root}{path}?immutable=1"), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI).map_err(err)?;
            readable(&c).map_err(err)?;
            c
        }
    };
    let mut games = HashMap::new();
    for row in rows(&con, "SELECT * FROM GameDetails").map_err(err)? {
        let mut entry = Map::new();
        for (k, v) in row.iter().filter(|(k, _)| !INTERNAL.contains(&k.as_str())) {
            let v = match (k.as_str(), v) {
                ("createdAt" | "updatedAt", v) => time(v),
                // a list with commas
                ("scripts", Value::String(s)) => info::split(s, &[","]).into(),
                (_, v) => v.clone(),
            };
            entry.insert(k.clone(), v);
        }
        let facts = Facts {
            section: SECTION,
            entry,
            rom: string(&row, "romName"),
            description: string(&row, "notes"),
            vps: string(&row, "extTableId"),
            vps_file: string(&row, "extTableVersionId"),
            rating: (number(&row, "extRating") * 2).clamp(0, 10),
            ..Default::default()
        };
        games.insert(number(&row, "pupId"), facts);
    }
    // not in every version
    let more = |sql: &str| rows(&con, sql).unwrap_or_default();
    for row in more("SELECT gameId, type, filename, lastModified, raw FROM Highscores") {
        let Some(g) = games.get_mut(&number(&row, "gameId")) else { continue };
        let mut score = Map::new();
        let file = string(&row, "filename");
        info::put(&mut score, "Type", string(&row, "type"));
        info::put(&mut score, "File", file.rsplit(['\\', '/']).next().unwrap_or_default());
        info::put(&mut score, "Date", row.iter().find(|(k, _)| k == "lastModified").map_or(Value::Null, |(_, v)| time(v)));
        info::put(&mut score, "Text", lines(&string(&row, "raw")));
        g.entry.insert("Highscore".into(), score.into());
    }
    for row in more("SELECT gameId, createdAt, newRaw FROM HighscoreVersions ORDER BY gameId, createdAt") {
        let Some(g) = games.get_mut(&number(&row, "gameId")) else { continue };
        let text = lines(&string(&row, "newRaw"));
        let list = g.entry.entry("HighscoreHistory").or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(list) = list else { continue };
        if !text.is_empty() && list.last().is_none_or(|l| l["Text"] != text) {
            let date = row.iter().find(|(k, _)| k == "createdAt").map_or(Value::Null, |(_, v)| time(v));
            list.push(serde_json::json!({ "Date": date, "Text": text }));
        }
    }
    for g in games.values_mut() {
        if g.entry.get("HighscoreHistory").is_some_and(|h| h.as_array().is_some_and(Vec::is_empty)) {
            g.entry.shift_remove("HighscoreHistory");
        }
    }
    let files = more("SELECT id, filename FROM GameEntry").iter().map(|r| (crate::scan::table_key(&string(r, "filename")), number(r, "id"))).collect();
    let vps = std::fs::read(dir.join("vpsdb.json")).ok().map(|b| Vps::parse(&b)).unwrap_or_default();
    Ok(Studio { games, files, vps })
}

/// Milliseconds since 1970 as a date in UTC; other values stay
fn time(v: &Value) -> Value {
    match v.as_i64() {
        Some(ms) => info::iso(ms.div_euclid(1000)).into(),
        None => v.clone(),
    }
}

/// With the line ends of one kind, without blanks at their ends
fn lines(text: &str) -> String {
    text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// The Virtual Pinball Spreadsheet: id -> table
#[derive(Default)]
pub struct Vps(HashMap<String, VpsTable>);

impl Vps {
    fn parse(json: &[u8]) -> Self {
        let Ok(Value::Array(list)) = serde_json::from_slice(json) else { return Self::default() };
        let tables = list.into_iter().filter_map(|t| if let Value::Object(m) = t { Some(m) } else { None });
        Self(tables.filter_map(|m| Some((m.get("id")?.as_str()?.to_string(), VpsTable(m)))).collect())
    }

    pub fn get(&self, id: &str) -> Option<&VpsTable> {
        self.0.get(id)
    }
}

/// A table of it, as it is in the file
pub struct VpsTable(Map<String, Value>);

impl VpsTable {
    fn text(&self, key: &str) -> String {
        self.0.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string()
    }

    pub fn name(&self) -> &str {
        self.0.get("name").and_then(Value::as_str).unwrap_or_default()
    }

    /// Its number in the IPDB, from the address of the page there
    fn ipdb(&self) -> String {
        let url = self.text("ipdbUrl");
        info::ipdb(url.rsplit(|c: char| !c.is_ascii_digit()).next().unwrap_or_default())
    }

    pub fn facts(&self) -> Facts {
        Facts { manufacturer: self.text("manufacturer"), year: self.0.get("year").and_then(Value::as_i64).filter(|y| *y > 0), kind: self.text("type"), themes: strings(self.0.get("theme")), ipdb: self.ipdb(), ..Default::default() }
    }

    /// The version of a table with this id
    pub fn file(&self, id: &str) -> Option<&Map<String, Value>> {
        self.0.get("tableFiles")?.as_array()?.iter().filter_map(Value::as_object).find(|f| f.get("id").and_then(Value::as_str).is_some_and(|i| i == id))
    }

    /// The part of the section: the table, and 'file' as the version of it that is used
    pub fn section(&self, file: Option<&Map<String, Value>>) -> Map<String, Value> {
        let mut m = Map::new();
        let copy = |m: &mut Map<String, Value>, from: &Map<String, Value>, keys: &[(&str, &str)]| {
            for (key, name) in keys {
                info::put(m, name, from.get(*key).cloned().unwrap_or(Value::Null));
            }
        };
        copy(&mut m, &self.0, &[("id", "Id"), ("name", "Name"), ("manufacturer", "Manufacturer"), ("year", "Year"), ("type", "Type"), ("players", "Players"), ("designers", "Designers"), ("theme", "Themes"), ("MPU", "MPU"), ("ipdbUrl", "IPDBUrl")]);
        if let Some(f) = file {
            let mut t = Map::new();
            copy(&mut t, f, &[("id", "Id"), ("version", "Version"), ("edition", "Edition"), ("tableFormat", "Format"), ("authors", "Authors"), ("features", "Features"), ("comment", "Comment"), ("imgUrl", "Image")]);
            let urls: Vec<Value> = f.get("urls").and_then(Value::as_array).into_iter().flatten().filter_map(|u| u.get("url").cloned()).collect();
            info::put(&mut t, "Urls", urls);
            if let Some(ms) = f.get("updatedAt") {
                info::put(&mut t, "Updated", time(ms));
            }
            m.insert("File".into(), t.into());
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::info::Work;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn installation() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_studio_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("resources")).unwrap();
        assert!(read(&d).is_err());
        let con = Connection::open(d.join("resources/vpin-studio.db")).unwrap();
        con.execute_batch(
            "CREATE TABLE GameDetails (id bigint, pupId integer, createdAt datetime, extTableId varchar, extTableVersionId varchar, romName varchar, notes varchar, tableVersion varchar, eventLog varchar, templateId bigint, extRating integer, nvOffset integer, scripts varchar, pupPack varchar);
             INSERT INTO GameDetails VALUES (100, 5, 1722523337199, 'vps1', 'f2', 'dd_p7', 'play it', '1.2', 'long', 7, 3, 0, 'core.vbs,controller.vbs', NULL);
             INSERT INTO GameDetails VALUES (101, 6, 1722523337199, 'wrong', 'f9', NULL, NULL, NULL, NULL, NULL, 0, 0, NULL, NULL);
             CREATE TABLE GameEntry (id integer, emuId integer, filename varchar); INSERT INTO GameEntry VALUES (5, 1, 'Dr. Dude (Bally 1990).vpx');
             CREATE TABLE Highscores (id bigint, gameId integer, type varchar, filename varchar, lastModified datetime, raw varchar);
             INSERT INTO Highscores VALUES (1, 5, 'NVRam', 'K:\\nvram\\dd_p7.nv', 1000, 'BEST' || char(13,10) || '1) ANN  5 ' || char(13,10));
             CREATE TABLE HighscoreVersions (id bigint, createdAt datetime, gameId integer, newRaw varchar);
             INSERT INTO HighscoreVersions VALUES (3, 2000, 5, 'B'), (2, 1000, 5, 'A'), (4, 3000, 5, 'B'), (5, 1, 6, NULL);",
        )
        .unwrap();
        drop(con);
        let vps = json!([
            {"id": "vps1", "name": "Dr. Dude and His Excellent Ray", "manufacturer": "Bally", "year": 1990, "type": "SS", "theme": ["Music"], "ipdbUrl": "https://www.ipdb.org/machine.cgi?id=737", "players": 4,
             "tableFiles": [{"id": "f1"}, {"id": "f2", "version": "1.2", "authors": ["Ann"], "features": ["VR"], "urls": [{"url": "https://x/1"}]}]},
            {"id": "wrong", "name": "Conan", "manufacturer": "Rowamet", "year": 1983, "type": "EM", "tableFiles": []}
        ]);
        std::fs::write(d.join("resources/vpsdb.json"), vps.to_string()).unwrap();
        for dir in [d.clone(), d.join("resources")] {
            assert_eq!(read(&dir).unwrap().len(), 2);
        }
        let studio = Arc::new(read(&d).unwrap());
        assert!(studio.of(None, "other").is_none());

        // without Popper, by the file name
        let work = Work { stem: "Dr. Dude (Bally 1990)".into(), studio: Some(studio.clone()), ..Default::default() };
        let c = Value::Object(work.content(Map::new(), None));
        assert_eq!(c["Info"], json!({"IPDBId": "737", "Title": "Dr. Dude", "Manufacturer": "Bally", "Year": 1990, "Type": "SS", "Themes": ["Music"], "VPSId": "vps1", "Authors": ["Ann"], "Rom": "dd_p7", "Description": "play it"}));
        assert_eq!(c["User"], json!({"Rating": 6}));
        let s = &c["VPinStudio"];
        assert_eq!(s.as_object().unwrap().keys().collect::<Vec<_>>(), ["createdAt", "extTableId", "extTableVersionId", "romName", "notes", "tableVersion", "extRating", "scripts", "Highscore", "HighscoreHistory", "VPS"]);
        assert_eq!((&s["createdAt"], &s["scripts"]), (&json!("2024-08-01T14:42:17Z"), &json!(["core.vbs", "controller.vbs"])));
        assert_eq!(s["Highscore"], json!({"Type": "NVRam", "File": "dd_p7.nv", "Date": "1970-01-01T00:00:01Z", "Text": "BEST\n1) ANN  5"}));
        assert_eq!(s["HighscoreHistory"], json!([{"Date": "1970-01-01T00:00:01Z", "Text": "A"}, {"Date": "1970-01-01T00:00:02Z", "Text": "B"}]));
        assert_eq!(s["VPS"]["File"], json!({"Id": "f2", "Version": "1.2", "Authors": ["Ann"], "Features": ["VR"], "Urls": ["https://x/1"]}));

        // with Popper, by its number. The entry of another table does not give the maker and the year
        let facts = Facts { id: Some(6), section: "PinUP", ..Default::default() };
        let work = Work { stem: "Golden Axe".into(), studio: Some(studio.clone()), facts: Some(Arc::new(facts.clone())), ..Default::default() };
        let c = Value::Object(work.content(Map::new(), None));
        assert_eq!(c["Info"], json!({"Title": "Golden Axe", "VPSId": "wrong"}));
        // the databases disagree: the table whose name fits wins
        let facts = Facts { id: Some(5), vps: "wrong".into(), ..facts };
        let work = Work { stem: "Dr. Dude".into(), studio: Some(studio), facts: Some(Arc::new(facts)), ..Default::default() };
        assert_eq!(work.content(Map::new(), None)["Info"]["VPSId"], "vps1");
        let _ = std::fs::remove_dir_all(&d);
    }
}
