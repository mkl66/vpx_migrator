//! The database of PinUP Popper (PUPDatabase.db, SQLite). Only read.

use crate::info::{self, Facts};
use crate::scan::{Game, decode, table_key};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The section of the .info
const SECTION: &str = "PinUP";

/// The columns of 'Games' with the names they have in the section, first and always there: tools read them
const NAMES: [(&str, &str); 18] = [
    ("GameID", "GameID"),
    ("EmuName", "Emulator"),
    ("GameFileName", "GameFileName"),
    ("GameName", "GameName"),
    ("GameDisplay", "GameDisplay"),
    ("GAMEVER", "Version"),
    ("Manufact", "Manufacturer"),
    ("GameYear", "Year"),
    ("GameType", "Type"),
    ("TAGS", "Tags"),
    ("Category", "Category"),
    ("GameTheme", "Theme"),
    ("Author", "Authors"),
    ("DesignedBy", "DesignedBy"),
    ("NumPlayers", "Players"),
    ("IPDBNum", "IPDBNum"),
    ("ROM", "ROM"),
    ("WEBGameID", "VPSId"),
];

/// Opens a database only for reading
pub fn open(db: &Path) -> rusqlite::Result<Connection> {
    let con = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let _ = con.busy_timeout(std::time::Duration::from_secs(3));
    Ok(con)
}

/// A field as JSON; texts are not always UTF-8
pub fn value(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => i.into(),
        ValueRef::Real(f) => f.into(),
        ValueRef::Text(t) | ValueRef::Blob(t) => match decode(t).trim() {
            "" => Value::Null,
            t => t.into(),
        },
    }
}

/// The filled columns of a row: those with 0 say nothing
pub fn columns(r: &Row, names: &[String]) -> Vec<(String, Value)> {
    names.iter().enumerate().filter_map(|(i, n)| Some((n.clone(), value(r.get_ref(i).ok()?)))).filter(|(_, v)| !v.is_null() && *v != 0 && *v != "0").collect()
}

/// The filled columns of all rows of a query
pub fn rows(con: &Connection, sql: &str) -> rusqlite::Result<Vec<Vec<(String, Value)>>> {
    let mut stmt = con.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().into_iter().map(str::to_string).collect();
    let rows = stmt.query_map([], |r| Ok(columns(r, &names)))?;
    rows.collect()
}

fn get<'a>(row: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    row.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v)
}

pub fn string(row: &[(String, Value)], name: &str) -> String {
    match get(row, name) {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => String::new(),
    }
}

pub fn number(row: &[(String, Value)], name: &str) -> i64 {
    match get(row, name) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(v) => v.as_i64().or(v.as_f64().map(|f| f as i64)).unwrap_or(0),
        None => 0,
    }
}

/// The games by their file name without .vpx (lower case)
pub fn read(db: &Path) -> Result<HashMap<String, Game>, String> {
    let err = |e: rusqlite::Error| format!("{}: {e}", db.display());
    let con = open(db).map_err(err)?;
    let games = rows(&con, "SELECT * FROM Games").map_err(err)?;
    // the other tables are not in every version
    let more = |sql: &str| rows(&con, sql).unwrap_or_default();
    let by_id = |sql: &str| more(sql).into_iter().map(|r| (number(&r, "GameID"), r)).collect::<HashMap<i64, Vec<(String, Value)>>>();
    let emulators: HashMap<i64, Value> = more("SELECT EMUID, EmuName FROM Emulators").iter().filter_map(|r| Some((number(r, "EMUID"), get(r, "EmuName")?.clone()))).collect();
    let stats = by_id("SELECT * FROM GamesStats");
    // Popper notes the local time
    let runs = by_id("SELECT GameID, strftime('%Y-%m-%dT%H:%M:%SZ', LastPlayed, 'utc') AS Run FROM GamesStats");
    let extra = by_id("SELECT * FROM GamesExtra");
    let favorites = by_id("SELECT DISTINCT GameID FROM PlayListDetails WHERE isFav > 0");
    let lists = playlists(&con);

    // a file can have several entries ("cloned", or a copy in the new layout): the visible one counts, then that of
    // the file in the folder with all tables, then that which says most
    let mut found: HashMap<String, ((bool, bool, usize), Game)> = HashMap::new();
    for row in games {
        let file = string(&row, "GameFileName");
        if file.is_empty() {
            continue;
        }
        let id = number(&row, "GameID");
        let rank = (number(&row, "Visible") != 0, !file.contains(['\\', '/']), row.len());
        let mut row = row;
        if let Some(n) = emulators.get(&number(&row, "EMUID")) {
            row.push(("EmuName".into(), n.clone()));
        }
        let mut entry = Map::new();
        for (column, name) in NAMES {
            let v = match column {
                "GameYear" => info::year(&string(&row, column)).into(),
                _ => get(&row, column).cloned().unwrap_or(Value::Null),
            };
            entry.insert(name.into(), v);
        }
        entry.insert("Visible".into(), number(&row, "Visible").into());
        let others = [Some(&row), stats.get(&id), extra.get(&id)].into_iter().flatten().flatten();
        for (k, v) in others.filter(|(k, _)| !NAMES.iter().any(|(c, _)| c.eq_ignore_ascii_case(k)) && !["EMUID", "UniqueID"].contains(&k.as_str())) {
            entry.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let favorite = favorites.contains_key(&id);
        if favorite {
            entry.insert("Favorite".into(), 1.into());
        }
        let mut tags = info::split(&string(&row, "TAGS"), &[","]);
        let mut mine: Vec<Value> = Vec::new();
        for l in lists.iter().filter(|l| l.games.contains(&id)) {
            mine.push(l.name.clone().into());
            if l.by_hand && !tags.contains(&l.name) {
                tags.push(l.name.clone());
            }
        }
        if !mine.is_empty() {
            entry.insert("Playlists".into(), mine.into());
        }
        let stat = |n: &str| stats.get(&id).map_or(0, |r| number(r, n));
        let (name, display, rom) = (string(&row, "GameName"), string(&row, "GameDisplay"), string(&row, "ROM"));
        let facts = Facts {
            id: Some(id),
            section: SECTION,
            entry,
            title: info::plain_title(if display.is_empty() { &name } else { &display }),
            manufacturer: string(&row, "Manufact"),
            year: info::year(&string(&row, "GameYear")),
            kind: string(&row, "GameType"),
            themes: info::split(&string(&row, "GameTheme"), &[",", " - "]),
            authors: info::split(&string(&row, "Author"), &[","]),
            rom: rom.clone(),
            description: string(&row, "Notes"),
            ipdb: info::ipdb(&string(&row, "IPDBNum")),
            vps: string(&row, "WEBGameID"),
            // where VPin Studio and the tools of the VPS database note the file
            vps_file: string(&row, "CUSTOM2"),
            rating: (number(&row, "GameRating") * 2).clamp(0, 10),
            favorite,
            last_run: runs.get(&id).map(|r| string(r, "Run")).unwrap_or_default(),
            starts: stat("NumberPlays"),
            seconds: stat("TimePlayedSecs"),
            tags,
        };
        let game = Game { name, display, rom, title: None, facts: Some(Arc::new(facts)) };
        let key = table_key(&file);
        if found.get(&key).is_none_or(|(r, _)| rank > *r) {
            found.insert(key, (rank, game));
        }
    }
    Ok(found.into_iter().map(|(k, (_, g))| (k, g)).collect())
}

struct Playlist {
    name: String,
    games: std::collections::HashSet<i64>,
    /// Put together by hand, not by a query
    by_hand: bool,
}

/// The playlists and their games. A list can be a query, which is run as Popper does it (the connection only reads);
/// one that shows a part or a random choice says nothing about a table
fn playlists(con: &Connection) -> Vec<Playlist> {
    let mut out = Vec::new();
    for l in rows(con, "SELECT PlayListID, PlayName, PlayDisplay, PlayListType, PlayListSQL FROM PlayLists").unwrap_or_default() {
        let sql = string(&l, "PlayListSQL");
        let by_hand = number(&l, "PlayListType") != 1;
        let lower = sql.to_lowercase();
        let query = if by_hand {
            format!("SELECT GameID FROM PlayListDetails WHERE PlayListID = {}", number(&l, "PlayListID"))
        } else if !lower.trim_start().starts_with("select") || lower.contains("random(") || lower.contains("limit") {
            continue;
        } else {
            sql
        };
        let games = rows(con, &query).unwrap_or_default().iter().map(|r| number(r, "GameID")).filter(|id| *id > 0).collect::<std::collections::HashSet<i64>>();
        let name = Some(string(&l, "PlayDisplay")).filter(|n| !n.is_empty()).unwrap_or_else(|| string(&l, "PlayName"));
        if !games.is_empty() && !name.is_empty() {
            out.push(Playlist { name, games, by_hand });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn database() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_popper_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("PUPDatabase.db");
        let con = Connection::open(&db).unwrap();
        con.execute_batch(
            "CREATE TABLE Emulators (EMUID INTEGER, EmuName TEXT); INSERT INTO Emulators VALUES (7, 'VPX SS');
             CREATE TABLE Games (GameID INTEGER, EMUID INTEGER, GameName TEXT, GameFileName TEXT, GameDisplay TEXT, Visible INTEGER, Notes TEXT, GameYear INTEGER, ROM TEXT, Manufact TEXT, NumPlayers INTEGER, GameType TEXT, TAGS TEXT, Category TEXT, Author TEXT, GameTheme TEXT, GameRating INTEGER, CUSTOM2 TEXT, GAMEVER TEXT, IPDBNum TEXT, DesignedBy TEXT, WEBGameID TEXT, WebLinkURL TEXT);
             INSERT INTO Games VALUES (5, 7, 'Dr Dude', 'sub\\Dr. Dude (Bally 1990).vpx', 'Dr. Dude (Bally 1990)', 1, 'a note', 1990, 'dd_p7', 'Bally', 4, 'SS', 'VR, MOD', 'Music', 'Ann, Bob', 'Music - Party', 4, 'file1', '1.2', '737', 'D', 'vps1', '');
             INSERT INTO Games VALUES (6, 7, 'Dr Dude (cloned)', 'dr. dude (bally 1990).vpx', 'Clone', 0, NULL, 19981982, 'x', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);
             CREATE TABLE GamesStats (UniqueID INTEGER, GameID INTEGER, LastPlayed DATETIME, NumberPlays INTEGER, TimePlayedSecs INTEGER);
             INSERT INTO GamesStats VALUES (99, 5, '2024-06-19 16:22:14.621', 6, 281);
             CREATE TABLE PlayLists (PlayListID INTEGER, PlayName TEXT, PlayDisplay TEXT, PlayListType INTEGER, PlayListSQL TEXT);
             INSERT INTO PlayLists VALUES (1, 'hand', 'Party Tables', 0, NULL), (2, 'q', 'Bally', 1, 'select * from games where Manufact=\"Bally\" order by gamename;'), (3, 'r', 'Random', 1, 'Select * from games order by random() LIMIT 10'), (4, 'bad', 'Bad', 1, 'select nothing from nowhere'), (5, 'evil', 'Evil', 1, 'delete from games');
             CREATE TABLE PlayListDetails (PlayListID INTEGER, GameID INTEGER, isFav INTEGER); INSERT INTO PlayListDetails VALUES (1, 5, 1), (2, 6, 0);",
        )
        .unwrap();
        // Windows-1252
        con.execute("UPDATE Games SET Category = CAST(x'4DFC' AS TEXT) WHERE GameID = 5", []).unwrap();
        drop(con);
        let games = read(&db).unwrap();
        assert_eq!(games.len(), 1);
        let g = &games["dr. dude (bally 1990)"];
        assert_eq!((g.name.as_str(), g.display.as_str(), g.rom.as_str()), ("Dr Dude", "Dr. Dude (Bally 1990)", "dd_p7"));
        let f = g.facts.as_ref().unwrap();
        assert_eq!((f.id, f.title.as_str(), f.year, f.rating, f.favorite, f.starts, f.seconds), (Some(5), "Dr. Dude", Some(1990), 8, true, 6, 281));
        assert_eq!((f.tags.join("|"), f.authors.join("|"), f.themes.join("|")), ("VR|MOD|Party Tables".into(), "Ann|Bob".into(), "Music|Party".into()));
        assert!(f.last_run.starts_with("2024-06-") && f.last_run.ends_with(":22:14Z"), "{}", f.last_run);
        let e = Value::Object(f.entry.clone());
        assert_eq!((&e["Emulator"], &e["Version"], &e["Category"], &e["Year"], &e["Players"]), (&json!("VPX SS"), &json!("1.2"), &json!("Mü"), &json!(1990), &json!(4)));
        assert_eq!((&e["Notes"], &e["CUSTOM2"], &e["NumberPlays"], &e["Playlists"], &e["Favorite"]), (&json!("a note"), &json!("file1"), &json!(6), &json!(["Party Tables", "Bally"]), &json!(1)));
        assert!(e.get("WebLinkURL").is_none() && e.get("EMUID").is_none() && e.get("UniqueID").is_none());
        // it is no database of Popper
        std::fs::write(d.join("other.db"), "text").unwrap();
        assert!(read(&d.join("other.db")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
