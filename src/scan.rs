//! Reading the source folder (old layout: all tables in one folder), the target folder
//! (new layout: one folder per table), and the database and media of the frontend:
//! PinUP Popper (SQLite), PinballX or PinballY (XML).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A table of the source folder: the .vpx and the files of the same name beside it
pub struct SourceTable {
    /// The file name without .vpx, also the name of its new folder
    pub stem: String,
    pub vpx: PathBuf,
    /// Files with the same name and another extension (.directb2s, .ini, .vbs, .info, ...)
    pub companions: Vec<PathBuf>,
    /// Size of all its files in bytes
    pub size: u64,
    /// The subfolders of the source folder: name (lower case) -> path; the same for all tables
    pub folders: std::sync::Arc<HashMap<String, PathBuf>>,
    /// What is in the music folder: name (lower case) -> path, is a folder; the same for all tables
    pub music: std::sync::Arc<HashMap<String, (PathBuf, bool)>>,
}

/// The folders and files in the music folders: beside the tables, then that of the VPX installation
/// above them ("Music" beside "Tables"), at last those of the folders beside this one: collections
/// sorted into Original, EM, SS ... often keep the music of all in one of them
fn scan_music(tables: &Path) -> HashMap<String, (PathBuf, bool)> {
    let mut found = HashMap::new();
    let mut dirs: Vec<PathBuf> = tables.ancestors().take(3).map(Path::to_path_buf).collect();
    let mut beside: Vec<PathBuf> = tables.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p != tables).collect();
    beside.sort();
    dirs.extend(beside);
    for dir in dirs {
        for entry in std::fs::read_dir(dir.join("music")).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name != "cache" {
                found.entry(name).or_insert((entry.path(), meta.is_dir()));
            }
        }
    }
    found
}

/// Subfolders of a tables folder that belong to VPX or to all tables, not to one table's DMD
pub const COMMON_FOLDERS: [&str; 10] = ["cache", "user", "music", "scripts", "tables", "pinmame", "vpinmame", "altsound", "altcolor", "pupvideos"];

impl SourceTable {
    /// The extensions of the companions, e.g. "directb2s ini"
    pub fn companion_text(&self) -> String {
        let mut ext: Vec<String> = self.companions.iter().filter_map(|p| p.extension().map(|e| e.to_string_lossy().to_lowercase())).collect();
        ext.sort();
        ext.join(" ")
    }
}

/// A folder of the target folder
pub struct TargetFolder {
    pub name: String,
    pub path: PathBuf,
    /// The .vpx files in it
    pub tables: Vec<String>,
}

/// What the target folder holds
pub struct Target {
    pub folders: Vec<TargetFolder>,
    /// File names (lower case) of all .vpx files in the folders -> the folder it is in
    pub vpx_names: HashMap<String, PathBuf>,
    /// (folder, .vpx file name lower case) of all tables
    pub pairs: std::collections::HashSet<(PathBuf, String)>,
}

impl Target {
    /// Whether table 'vpx' (file name) is in 'folder'
    pub fn has(&self, folder: &Path, vpx: &str) -> bool {
        self.pairs.contains(&(folder.to_path_buf(), vpx.to_lowercase()))
    }
}

fn is_vpx(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpx"))
}

fn sort_key(s: &str) -> String {
    s.to_lowercase()
}

/// The tables directly in 'dir' (not in its subfolders)
pub fn scan_source(dir: &Path) -> Result<Vec<SourceTable>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // all files, grouped by their name without extension
    let mut groups: HashMap<String, Vec<(PathBuf, u64)>> = HashMap::new();
    let mut folders = HashMap::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !COMMON_FOLDERS.contains(&name.as_str()) {
                folders.insert(name, entry.path());
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(stem) = path.file_stem() else { continue };
        groups.entry(stem.to_string_lossy().to_lowercase()).or_default().push((path, meta.len()));
    }
    let folders = std::sync::Arc::new(folders);
    let music = std::sync::Arc::new(scan_music(dir));
    let mut tables = Vec::new();
    for files in groups.into_values() {
        let Some((vpx, _)) = files.iter().find(|(p, _)| is_vpx(p)) else { continue };
        let vpx = vpx.clone();
        let stem = vpx.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let size = files.iter().map(|(_, s)| s).sum();
        let companions = files.into_iter().map(|(p, _)| p).filter(|p| *p != vpx).collect();
        tables.push(SourceTable { stem, vpx, companions, size, folders: folders.clone(), music: music.clone() });
    }
    tables.sort_by_cached_key(|t| sort_key(&t.stem));
    Ok(tables)
}

/// The subfolders of 'dir' and the tables in them
pub fn scan_target(dir: &Path) -> Result<Target, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut folders = Vec::new();
    let mut vpx_names = HashMap::new();
    let mut pairs = std::collections::HashSet::new();
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        let mut tables: Vec<String> = std::fs::read_dir(&path)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_vpx(p)).filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect())
            .unwrap_or_default();
        tables.sort_by_cached_key(|t| sort_key(t));
        for t in &tables {
            vpx_names.insert(t.to_lowercase(), path.clone());
            pairs.insert((path.clone(), t.to_lowercase()));
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        folders.push(TargetFolder { name, path, tables });
    }
    folders.sort_by_cached_key(|f| sort_key(&f.name));
    Ok(Target { folders, vpx_names, pairs })
}

/// What the frontend knows of a table
#[derive(Clone, Default)]
pub struct Game {
    /// The name of its media files (Popper: GameName, PinballX and PinballY: the description)
    pub name: String,
    pub display: String,
    pub rom: String,
    /// PinballX also shows media whose name is only alike; none for Popper, which wants the exact name
    pub title: Option<Title>,
    /// All it says of the table, for the .info
    pub facts: Option<std::sync::Arc<crate::info::Facts>>,
}

/// The title of a game, to find media whose name is only alike: the demo media of PinballX for "Big Game (Stern 1980)"
/// are "Big Game.png" and "Big Game (Stern) (1980) (JPSalas, Iceman5000) (1.0.2).f4v"
#[derive(Clone, PartialEq, Debug)]
pub struct Title {
    /// The text before the first bracket: only letters and digits, lower case, without "the"
    key: String,
    /// The year in the brackets
    year: Option<String>,
    /// Another game has this title and another year: a file without a year could be of either
    shared: bool,
}

impl Title {
    pub fn new(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let (title, rest) = name.split_at(name.find(['(', '[']).unwrap_or(name.len()));
        let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
        let key: String = words(title).into_iter().filter(|w| w != "the").collect();
        let year = words(rest).into_iter().find(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20")) && w.bytes().all(|b| b.is_ascii_digit()));
        (!key.is_empty()).then_some(Self { key, year, shared: false })
    }

    /// Whether a media file of the same title and 'year' can belong to this game
    fn fits(&self, year: &Option<String>) -> bool {
        match (&self.year, year) {
            (Some(a), Some(b)) => a == b,
            _ => !self.shared,
        }
    }
}

/// The maker and the year in the name of a table: "Big Game (Stern 1980)", also "Big Game (Stern) (1980)"
pub fn maker_year(name: &str) -> Option<(String, u16)> {
    let mut before = String::new();
    for group in name.split(['(', '[']).skip(1) {
        let words: Vec<&str> = group.split([')', ']']).next().unwrap_or("").split([' ', ',']).filter(|w| !w.is_empty()).collect();
        let year = |w: &&str| w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()) && ("1900".."2100").contains(w);
        if let Some(i) = words.iter().rposition(year) {
            let maker = if i > 0 { words[..i].join(" ") } else { before };
            return Some((maker, words[i].parse().ok()?));
        }
        before = words.join(" ");
    }
    None
}

/// The games of the database of a frontend, by their file name without .vpx (lower case). The content tells which
/// frontend it is: a SQLite file is Popper's, else it is the XML of PinballX or PinballY. Only read.
pub fn read_games(db: &Path) -> Result<HashMap<String, Game>, String> {
    use std::io::Read;
    let mut start = Vec::new();
    std::fs::File::open(db).and_then(|f| f.take(16).read_to_end(&mut start)).map_err(|e| format!("{}: {e}", db.display()))?;
    if !start.starts_with(b"SQLite format 3") && start.iter().any(|b| !b.is_ascii_whitespace()) && db.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")) {
        read_xml_folder(db)
    } else {
        crate::popper::read(db)
    }
}

/// The games of an XML file of PinballX or PinballY, and those of the other XML files beside it (a system can have
/// several lists). What the chosen file says goes first.
fn read_xml_folder(db: &Path) -> Result<HashMap<String, Game>, String> {
    let stats = crate::stats::read(db);
    let mut games = read_xml(db, &stats)?;
    let mut others: Vec<PathBuf> = db.parent().and_then(|d| std::fs::read_dir(d).ok()).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    others.retain(|p| p != db && p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")));
    others.sort();
    for p in others {
        for (stem, game) in read_xml(&p, &stats).unwrap_or_default() {
            games.entry(stem).or_insert(game);
        }
    }
    let mut years: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    for t in games.values().filter_map(|g| g.title.as_ref()) {
        years.entry(t.key.clone()).or_default().extend(t.year.clone());
    }
    for t in games.values_mut().filter_map(|g| g.title.as_mut()) {
        t.shared = years[&t.key].len() > 1;
    }
    Ok(games)
}

/// The games of one XML file: <menu><game name="file"><description>Title (Maker Year)</description><rom>...</rom></game></menu>
fn read_xml(db: &Path, stats: &crate::stats::Stats) -> Result<HashMap<String, Game>, String> {
    let err = |e: String| format!("{}: {e}", db.display());
    let text = escape_ampersands(&decode(&std::fs::read(db).map_err(|e| err(e.to_string()))?));
    let doc = roxmltree::Document::parse(&text).map_err(|e| err(e.to_string()))?;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("menu") {
        return Err(err(tr!("not a database of PinballX or PinballY", "keine Datenbank von PinballX oder PinballY").into()));
    }
    let mut games = HashMap::new();
    let pinbally = stats.pinbally || root.descendants().any(|n| ["ipdbid", "title"].contains(&n.tag_name().name().to_lowercase().as_str()));
    for node in root.children().filter(|n| n.tag_name().name().eq_ignore_ascii_case("game")) {
        let field = |name: &str| node.children().find(|n| n.tag_name().name().eq_ignore_ascii_case(name)).and_then(|n| n.text()).unwrap_or_default().trim().to_string();
        let file = node.attributes().find(|a| a.name().eq_ignore_ascii_case("name")).map(|a| a.value().trim()).unwrap_or_default();
        if !file.is_empty() {
            // the description is the name of the media; PinballY adds a <title> if that is not "Title (Maker Year)"
            let description = field("description");
            let display = match field("title") {
                t if t.is_empty() => description.clone(),
                t => match [field("manufacturer"), field("year")].iter().filter(|s| !s.is_empty() && *s != "0").cloned().collect::<Vec<_>>().join(" ") {
                    s if s.is_empty() => t,
                    s => format!("{t} ({s})"),
                },
            };
            let mut title = Title::new(&description);
            if let Some(t) = title.as_mut().filter(|t| t.year.is_none()) {
                t.year = Some(field("year")).filter(|y| !y.is_empty());
            }
            let mut facts = xml_facts(&node, if pinbally { "PinballY" } else { "PinballX" });
            facts.title = crate::info::plain_title(&display);
            stats.add(&mut facts, [&display, &description]);
            games.entry(table_key(file)).or_insert(Game { name: media_name(&description), rom: field("rom"), display, title, facts: Some(std::sync::Arc::new(facts)) });
        }
    }
    Ok(games)
}

/// All fields of a game in an XML file
fn xml_facts(node: &roxmltree::Node, section: &'static str) -> crate::info::Facts {
    use crate::info::{ipdb, split, year};
    let mut f = crate::info::Facts { section, ..Default::default() };
    f.entry.insert("name".into(), node.attributes().find(|a| a.name().eq_ignore_ascii_case("name")).map_or("", |a| a.value().trim()).into());
    for n in node.children().filter(|n| n.is_element()) {
        let (name, text) = (n.tag_name().name(), n.text().unwrap_or_default().trim());
        if text.is_empty() {
            continue;
        }
        crate::info::put(&mut f.entry, name, crate::stats::field(text));
        match name.to_lowercase().as_str() {
            "manufacturer" => f.manufacturer = text.into(),
            "year" => f.year = year(text),
            "type" => f.kind = text.into(),
            "theme" => f.themes = split(text, &[",", " - "]),
            "author" => f.authors = split(text, &[","]),
            "rom" => f.rom = text.into(),
            "comment" => f.description = text.into(),
            "ipdbnr" | "ipdbid" => f.ipdb = ipdb(text),
            "vpsid" => f.vps = text.into(),
            "rating" => f.rating = crate::stats::rating(text),
            "favorite" => f.favorite = crate::stats::yes(text),
            "tags" => f.tags = split(text, &[","]),
            _ => {}
        }
    }
    f
}

/// The characters 0x80 to 0x9f of Windows-1252; the others are the same as in Latin-1
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', //
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The text of an XML file: UTF-8, UTF-16 with a byte order mark, else Windows-1252 (as PinballY and old tools write it)
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |b: &[u8], unit: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| unit([c[0], c[1]])).collect::<Vec<_>>());
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.into(),
            Err(_) => bytes
                .iter()
                .map(|&b| match b {
                    0x80..=0x9f => WINDOWS_1252[b as usize - 0x80],
                    b => b as char,
                })
                .collect(),
        },
    }
}

/// Files written by hand often have a bare "&" ("Rock & Roll"), which is not allowed in XML
fn escape_ampersands(text: &str) -> String {
    let mut parts = text.split('&');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let entity = part.split_once(';').is_some_and(|(e, _)| matches!(e, "amp" | "lt" | "gt" | "quot" | "apos") || e.strip_prefix('#').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_hexdigit() || c == 'x')));
        out += if entity { "&" } else { "&amp;" };
        out += part;
    }
    out
}

/// The name PinballX and PinballY give the media of a game: its description, with the characters replaced that a file
/// name cannot have (as PinballY does it)
fn media_name(description: &str) -> String {
    description
        .chars()
        .filter_map(|c| match c {
            '<' => Some('('),
            '>' => Some(')'),
            '/' | '|' | '\\' => Some(';'),
            '*' => Some('+'),
            '"' => Some('\''),
            ':' | '?' => None,
            c => Some(c),
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// The key of a game: its file name without .vpx, lower case. The database can also have a path (PinballY)
pub fn table_key(file: &str) -> String {
    let file = file.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    file.strip_suffix(".vpx").map(str::to_string).unwrap_or(file)
}

/// A folder name made from a table name: no characters Windows forbids, no dot or blank at the end
pub fn folder_name(stem: &str) -> String {
    let name: String = stem.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c }).collect();
    let name = name.trim_end_matches(['.', ' ']).trim_start();
    if name.is_empty() { "_".into() } else { name.into() }
}

/// The media types that can be migrated: Popper's folder, the type of medias/(Type) name.ext (see media_names.rs),
/// the label of the switch and whether it is on by default
pub const MEDIA: [(&str, &str, &str, bool); 11] = [
    ("Wheel", "Wheel", "Wheel", true),
    ("PlayField", "Playfield", "Playfield-Video", true),
    ("BackGlass", "Backglass", "Backglass-Video", true),
    ("DMD", "DMD", "DMD-Video", false),
    ("Topper", "Topper", "Topper", false),
    ("Audio", "Audio", "Audio", false),
    ("AudioLaunch", "AudioLaunch", "Launch-Audio", false),
    ("Loading", "Loading", "Loading-Video", false),
    ("GameInfo", "Flyer", "Flyer", false),
    ("Logo", "Logo", "Logo", false),
    ("GameHelp", "Help", "Help", false),
];

/// The folders of PinballX and PinballY for each entry of MEDIA. A later one only counts for tables that have
/// nothing in those before it (a picture, when there is no video; the media of the desktop mode at last).
const XML_MEDIA: [&[&str]; MEDIA.len()] = [
    &["Wheel Images"],
    &["Table Videos", "Table Images", "Table Videos Desktop", "Table Images Desktop"],
    &["Backglass Videos", "Backglass Images"],
    &["DMD Videos", "DMD Images"],
    &["Topper Videos", "Topper Images"],
    &["Table Audio"],
    &["Launch Audio"],
    &["Loading Videos", "../Loading Videos"],
    // flyers and instruction cards lie above the systems, a flyer has a folder for each page: the first
    // page is taken, as there is only one (Flyer) for a table
    &[
        "Flyer Images/Front", "../Flyer Images/Front", "Flyer Images/Inside1", "../Flyer Images/Inside1", "Flyer Images/Inside2", "../Flyer Images/Inside2",
        "Flyer Images/Inside3", "../Flyer Images/Inside3", "Flyer Images/Inside4", "../Flyer Images/Inside4", "Flyer Images/Inside5", "../Flyer Images/Inside5",
        "Flyer Images/Inside6", "../Flyer Images/Inside6", "Flyer Images/Back", "../Flyer Images/Back",
    ],
    // they know no logo of a table (only those of the makers and the systems)
    &[],
    &["Instruction Cards", "../Instruction Cards"],
];

/// The label of entry 'i' of MEDIA in the current language
pub fn media_label(i: usize) -> &'static str {
    const ENGLISH: [&str; MEDIA.len()] = ["Wheel", "Playfield video", "Backglass video", "DMD video", "Topper", "Audio", "Launch audio", "Loading video", "Flyer", "Logo", "Help"];
    if crate::lang::german() { MEDIA[i].2 } else { ENGLISH[i] }
}

/// The media files of the media folder of a frontend (Popper: e.g. PinUpMedia\SS with Wheel, PlayField, ...;
/// PinballX and PinballY: e.g. Media\Visual Pinball with Wheel Images, Table Videos, ...)
pub struct MediaIndex {
    /// For each entry of MEDIA the folders with such media, the preferred one first
    by_type: Vec<Vec<MediaFolder>>,
    pub files: usize,
}

#[derive(Default)]
struct MediaFolder {
    /// File name without extension (lower case) -> files
    files: HashMap<String, Vec<PathBuf>>,
    /// Title -> the year in the file name, and the name as in 'files'
    titles: HashMap<String, Vec<(Option<String>, String)>>,
}

impl MediaFolder {
    /// Several instruction cards of a table are "Name.png", "Name 1.png", "Name 2.png" ...: a table without
    /// "Name.png" gets its first card. The numbered ones are no titles of their own.
    fn first_cards(&mut self) {
        let mut first: HashMap<String, (u32, String)> = HashMap::new();
        for stem in self.files.keys() {
            let Some((base, n)) = stem.rsplit_once(' ').and_then(|(b, n)| Some((b.trim_end(), n.parse::<u32>().ok().filter(|n| (1..=32).contains(n))?))) else { continue };
            let entry = first.entry(base.to_string()).or_insert((n, stem.clone()));
            if n < entry.0 {
                *entry = (n, stem.clone());
            }
        }
        for (base, (n, stem)) in first {
            // "Apollo 13.png" alone is a name with a number
            let own = self.files.contains_key(&base);
            if !own && n != 1 {
                continue;
            }
            for names in self.titles.values_mut() {
                names.retain(|(_, name)| !name.strip_prefix(base.as_str()).is_some_and(|r| r.trim_start().parse::<u32>().is_ok_and(|n| (1..=32).contains(&n))));
            }
            if !own {
                let paths = self.files[&stem].clone();
                self.files.insert(base.clone(), paths);
                if let Some(t) = Title::new(&base) {
                    self.titles.entry(t.key).or_default().push((t.year, base));
                }
            }
        }
    }
}

impl MediaIndex {
    /// The files of entry 'i' of MEDIA that have one of the names 'keys' (lower case), else those of 'title'
    pub fn find(&self, i: usize, keys: &[String], title: Option<&Title>) -> Vec<&PathBuf> {
        for folder in self.by_type.get(i).into_iter().flatten() {
            let mut found: Vec<&PathBuf> = keys.iter().filter_map(|k| folder.files.get(k)).flatten().collect();
            if let Some(t) = title.filter(|_| found.is_empty()) {
                let mut names: Vec<_> = folder.titles.get(&t.key).into_iter().flatten().filter(|(year, _)| t.fits(year)).collect();
                // the same year is better than none
                names.sort_by_key(|(year, name)| (year.is_none(), name));
                found = names.first().and_then(|(_, name)| folder.files.get(name)).into_iter().flatten().collect();
            }
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }
}

pub fn scan_media(dir: &Path) -> Result<MediaIndex, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    let (mut by_type, mut folders, mut files) = (Vec::new(), 0, 0);
    for ((popper, ..), xml) in MEDIA.iter().zip(XML_MEDIA) {
        let mut list = Vec::new();
        for name in std::iter::once(popper).chain(xml) {
            let Ok(rd) = std::fs::read_dir(dir.join(name)) else { continue };
            // the folder above this one can be there for any folder, so it proves nothing
            if !name.starts_with("..") {
                folders += 1;
            }
            let mut folder = MediaFolder::default();
            let cards = name.ends_with("Instruction Cards");
            for e in rd.flatten() {
                if !e.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let p = e.path();
                let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { continue };
                // PinballX: notes ("About this folder.txt"), links to videos in the net, the media of the system itself
                if name != popper && (stem == "- system -" || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("url"))) {
                    continue;
                }
                files += 1;
                let paths = folder.files.entry(stem.clone()).or_default();
                if paths.is_empty() {
                    if let Some(t) = Title::new(&stem) {
                        folder.titles.entry(t.key).or_default().push((t.year, stem));
                    }
                }
                paths.push(p);
            }
            if cards {
                folder.first_cards();
            }
            folder.files.values_mut().for_each(|v| v.sort());
            list.push(folder);
        }
        by_type.push(list);
    }
    if folders == 0 {
        return Err(tr!("no media folders (Popper: Wheel, PlayField ...; PinballX: Wheel Images, Table Videos ...) found", "keine Medien-Ordner (Popper: Wheel, PlayField ...; PinballX: Wheel Images, Table Videos ...) gefunden").into());
    }
    Ok(MediaIndex { by_type, files })
}

/// A subfolder of 'dir' with one of 'names', in any case of letters
fn subdir(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).find(|e| names.iter().any(|n| e.file_name().to_string_lossy().eq_ignore_ascii_case(n))).map(|e| e.path())
}

/// Whether there is a file in 'dir' or below
fn has_files(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        match e.file_type() {
            Ok(t) if t.is_file() => return true,
            Ok(t) if t.is_dir() => subdirs.push(e.path()),
            _ => {}
        }
    }
    subdirs.iter().any(|d| has_files(d))
}

/// The subfolders of 'dir' that are not empty (Popper makes an empty PuP folder for every ROM):
/// lower case name -> name
fn folders(dir: Option<&Path>) -> HashMap<String, String> {
    dir.and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && has_files(&e.path()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .map(|n| (n.to_lowercase(), n))
                .collect()
        })
        .unwrap_or_default()
}

/// The PinMAME folder (VPinMAME) and what is in it: roms, nvram, altsound, altcolor
pub struct PinMame {
    pub dir: PathBuf,
    pub roms_dir: Option<PathBuf>,
    pub nvram_dir: Option<PathBuf>,
    pub altsound_dir: Option<PathBuf>,
    pub altcolor_dir: Option<PathBuf>,
    /// ROM names (lower case, without .zip)
    pub roms: std::collections::HashSet<String>,
    /// NVRAM names (lower case, without .nv)
    pub nvrams: std::collections::HashSet<String>,
    /// AltSound folders: lower case -> name
    pub altsound: HashMap<String, String>,
    /// AltColor folders: lower case -> (name, is Serum colorization)
    pub altcolor: HashMap<String, (String, bool)>,
    /// ROM aliases of VPMAlias.txt: alias (lower case) -> the ROM PinMAME runs instead
    pub aliases: HashMap<String, String>,
    /// ROMs (lower case) that need other zips than the one with their name: split and full sets
    pub zips: HashMap<String, crate::romsets::Zips>,
}

impl PinMame {
    /// The ROM PinMAME runs for 'rom': its alias target (also over several aliases), else 'rom' itself
    pub fn resolve(&self, rom: &str) -> String {
        let mut name = rom.to_string();
        for _ in 0..8 {
            match self.aliases.get(&name.to_lowercase()) {
                Some(target) if !target.eq_ignore_ascii_case(&name) => name = target.clone(),
                _ => break,
            }
        }
        name
    }
    /// The names to look for the files of 'rom': the ROM of its alias first, then 'rom' itself
    pub fn rom_names(&self, rom: &str) -> Vec<String> {
        let real = self.resolve(rom);
        if real.eq_ignore_ascii_case(rom) { vec![rom.to_string()] } else { vec![real, rom.to_string()] }
    }
    /// The name of 'rom' (over its alias if it has one) whose files are in the roms folder, in its own or in other zips
    pub fn rom_found(&self, rom: &str) -> Option<String> {
        self.rom_names(rom).into_iter().find(|n| {
            let n = n.to_lowercase();
            self.roms.contains(&n) || self.zips.contains_key(&n)
        })
    }
    /// The zips to copy for the ROM 'name' of 'rom_found': the file, and its name in the target
    pub fn rom_zips(&self, name: &str) -> Vec<(PathBuf, String)> {
        match self.zips.get(&name.to_lowercase()) {
            Some(z) => z.files.iter().filter_map(|(from, to)| Some((self.rom_file(from)?, if to.eq_ignore_ascii_case(name) { name.to_string() } else { to.clone() }))).collect(),
            None => self.rom_file(name).map(|f| (f, name.to_string())).into_iter().collect(),
        }
    }
    pub fn rom_file(&self, rom: &str) -> Option<PathBuf> {
        Some(self.roms_dir.as_ref()?.join(format!("{rom}.zip")))
    }
    pub fn nvram_file(&self, rom: &str) -> Option<PathBuf> {
        Some(self.nvram_dir.as_ref()?.join(format!("{rom}.nv")))
    }
    /// The AltSound folder of a ROM
    pub fn altsound_of(&self, rom: &str) -> Option<(PathBuf, String)> {
        let name = self.altsound.get(&rom.to_lowercase())?;
        Some((self.altsound_dir.as_ref()?.join(name), name.clone()))
    }
    /// The AltColor folder of a ROM, and whether it is a Serum colorization
    pub fn altcolor_of(&self, rom: &str) -> Option<(PathBuf, String, bool)> {
        let (name, serum) = self.altcolor.get(&rom.to_lowercase())?;
        Some((self.altcolor_dir.as_ref()?.join(name), name.clone(), *serum))
    }
}

/// The PinMAME folder of a VPX 10.8 installation: VPinMAME beside the VPX exe
pub fn default_pinmame_dir(exe: &Path) -> Option<PathBuf> {
    subdir(exe.parent()?, &["VPinMAME"])
}

/// Reads the PinMAME folder: its subfolders roms (or rom), nvram, altsound and altcolor
pub fn scan_pinmame(dir: &Path) -> Result<PinMame, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    let roms_dir = subdir(dir, &["roms", "rom"]);
    let nvram_dir = subdir(dir, &["nvram"]);
    let altsound_dir = subdir(dir, &["altsound"]);
    let altcolor_dir = subdir(dir, &["altcolor"]);
    if roms_dir.is_none() && altsound_dir.is_none() && altcolor_dir.is_none() {
        return Err(trf!("{}: no subfolders roms, altsound or altcolor", "{}: keine Unterordner roms, altsound oder altcolor", dir.display()));
    }
    let names = |d: Option<&PathBuf>, ext: &str| -> std::collections::HashSet<String> {
        d.and_then(|d| std::fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).filter_map(|n| n.strip_suffix(ext).map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let roms = names(roms_dir.as_ref(), ".zip");
    let nvrams = names(nvram_dir.as_ref(), ".nv");
    let altsound = folders(altsound_dir.as_deref());
    // Serum colorizations (.cRZ, .cROM, .cROMc) go to serum/, the others (pin2dmd .pal/.vni/.pac) stay PinMAME's altcolor
    let altcolor = folders(altcolor_dir.as_deref())
        .into_iter()
        .map(|(k, name)| {
            let d = altcolor_dir.as_ref().map(|a| a.join(&name)).unwrap_or_default();
            let serum = std::fs::read_dir(&d)
                .map(|rd| rd.flatten().any(|e| e.path().extension().is_some_and(|x| ["crz", "crom", "cromc"].contains(&x.to_string_lossy().to_lowercase().as_str()))))
                .unwrap_or(false);
            (k, (name, serum))
        })
        .collect();
    let aliases = alias_file(dir).and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse_aliases(&t)).unwrap_or_default();
    let zips = roms_dir.as_ref().map(|d| crate::romsets::find(&roms, |n| d.join(format!("{n}.zip")))).unwrap_or_default();
    Ok(PinMame { dir: dir.to_path_buf(), roms_dir, nvram_dir, altsound_dir, altcolor_dir, roms, nvrams, altsound, altcolor, aliases, zips })
}

/// A further folder with ROMs, for the tables that run with VPMU (Stern SPIKE 2, Chicago Gaming ...). Its ROMs have
/// several gigabytes each and are often kept apart from those of PinMAME; the zips are not opened
pub struct Vpmu {
    /// ROM name (lower case) -> its zip
    roms: HashMap<String, PathBuf>,
}

impl Vpmu {
    pub fn len(&self) -> usize {
        self.roms.len()
    }
    pub fn rom_file(&self, rom: &str) -> Option<&PathBuf> {
        self.roms.get(&rom.to_lowercase())
    }
}

/// Reads the folder with the ROMs of VPMU: the zips in it, else those in its subfolder roms
pub fn scan_vpmu(dir: &Path) -> Result<Vpmu, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    let zips = |d: &Path| -> Result<HashMap<String, PathBuf>, String> {
        let rd = std::fs::read_dir(d).map_err(|e| format!("{}: {e}", d.display()))?;
        Ok(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) && p.is_file()).filter_map(|p| Some((p.file_stem()?.to_string_lossy().to_lowercase(), p))).collect())
    };
    let mut roms = zips(dir)?;
    if let Some(sub) = subdir(dir, &["roms", "rom"]).filter(|_| roms.is_empty()) {
        roms = zips(&sub)?;
    }
    if roms.is_empty() {
        return Err(trf!("{}: no ROMs (.zip)", "{}: keine ROMs (.zip)", dir.display()));
    }
    Ok(Vpmu { roms })
}

/// VPMAlias.txt in the PinMAME folder, in any case of letters
fn alias_file(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("VPMAlias.txt")).map(|e| e.path())
}

/// The lines "alias,rom" of VPMAlias.txt (comments start with # ; or //): alias (lower case) -> rom
pub fn parse_aliases(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        let Some((alias, rom)) = line.split_once(',') else { continue };
        let (alias, rom) = (alias.trim(), rom.split([',', '#', ';']).next().unwrap_or("").trim());
        if !alias.is_empty() && !rom.is_empty() {
            map.entry(alias.to_lowercase()).or_insert_with(|| rom.to_string());
        }
    }
    map
}

/// The PuP packs: the subfolders of PUPVideos, lower case -> name
pub struct PupIndex {
    pub dir: PathBuf,
    pub packs: HashMap<String, String>,
}

pub fn scan_pup(dir: &Path) -> Result<PupIndex, String> {
    if !dir.is_dir() {
        return Err(trf!("{}: folder not found", "{}: Ordner nicht gefunden", dir.display()));
    }
    Ok(PupIndex { dir: dir.to_path_buf(), packs: folders(Some(dir)) })
}

/// All files below 'dir', with their path relative to it
pub fn walk(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(dir.join(&rel)) else { continue };
        for e in rd.flatten() {
            let r = rel.join(e.file_name());
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(r),
                Ok(t) if t.is_file() => out.push((e.path(), r)),
                _ => {}
            }
        }
    }
    out.sort();
    out
}
