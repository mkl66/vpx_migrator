//! VPX Migrator: brings a VPX 10.8 table collection (all tables in one folder, organized with
//! PinUP Popper, PinballX or PinballY) into the VPX 10.9 layout with one folder per table.
//!
//! Top: the configuration (source folder, target folder, VPX exe, database and media of the frontend),
//! and the switches which parts of a table are migrated; all remembered.
//! Bottom: the tables of the source folder and the folders of the target folder.
//! Dragging a table onto "Neuer Folder" makes a folder of the table's name and copies the table
//! with the chosen parts into it, named as VPX 10.9 expects (see plan.rs); dragging it onto an
//! existing folder copies it into that folder.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod lang;
mod alias;
mod check;
mod copy;
mod groups;
mod info;
mod links;
mod media_names;
mod metal;
mod news;
mod plan;
mod popper;
mod profile;
mod report;
mod romsets;
mod scan;
mod script;
mod stats;
mod studio;
mod theme;
mod tree;

use eframe::egui::{self, Color32, Id, RichText, Sense, Vec2};
use scan::{MEDIA, MediaIndex, PinMame, Game, PupIndex, SourceTable, Target, TargetFolder, Vpmu};
use script::ScriptInfo;
use links::Link;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// What is dragged: the indices of source tables
struct DragTables(Vec<usize>);

/// A selection being drawn with the mouse over the source list
struct Rubber {
    /// The table where it started
    start: usize,
    /// What was selected before (kept with Ctrl)
    base: BTreeSet<usize>,
}

enum ScanMsg {
    Source(u64, Result<Vec<SourceTable>, String>),
    Target(u64, Result<Target, String>),
    Media(u64, Result<MediaIndex, String>),
    PinMame(u64, Result<PinMame, String>),
    Pup(u64, Result<PupIndex, String>),
    Vpmu(u64, Result<Vpmu, String>),
    Studio(u64, Result<Arc<studio::Studio>, String>),
    /// What the scripts of the source tables tell: table (lower case) -> info
    Scripts(u64, HashMap<String, ScriptInfo>),
    /// What is new in the source of migrated tables: table (lower case) -> changes
    Updates(u64, HashMap<String, Vec<String>>),
    /// A target folder moved to the recycle bin (or why not)
    Deleted(PathBuf, Result<(), String>),
    /// The structure of a target folder, for its flyover
    Tree(PathBuf, tree::Tree),
    /// The result of the check of the target folder
    Check(u64, Vec<check::Folder>),
    /// Media in the target folders have been renamed
    Renamed(media_names::Renamed),
    /// There is a newer version of this program
    Newer(String),
}

/// A background reading of something a path of the configuration points to
struct Scanned<T> {
    data: Option<T>,
    /// The path 'data' belongs to
    path: String,
    generation: u64,
    busy: bool,
    error: Option<String>,
}

impl<T> Default for Scanned<T> {
    fn default() -> Self {
        Self { data: None, path: String::new(), generation: 0, busy: false, error: None }
    }
}

impl<T> Scanned<T> {
    /// A new path: forgets the old data; true if it should be read
    fn new_path(&mut self, path: &str) -> bool {
        if path == self.path {
            return false;
        }
        self.path = path.into();
        self.data = None;
        self.error = None;
        self.busy = false;
        self.generation += 1;
        true
    }
    fn start(&mut self) -> u64 {
        self.generation += 1;
        self.busy = true;
        self.generation
    }
    fn receive(&mut self, generation: u64, r: Result<T, String>) {
        if generation == self.generation {
            self.busy = false;
            match r {
                Ok(d) => self.data = Some(d),
                Err(e) => self.error = Some(e),
            }
        }
    }
}

/// The table being copied
struct Busy {
    table: String,
    total: u64,
    done: u64,
    file: String,
}

/// A copy waiting for the answer what to do with files already there
struct Pending {
    job: copy::Job,
    conflicts: Vec<String>,
    /// The table, and where it was noted to be before (restored when not copied)
    source_vpx: PathBuf,
    old_link: Option<Link>,
}

/// What the source tables are sorted by
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Name,
    Size,
    Year,
    Maker,
}

impl Sort {
    const ALL: [Sort; 4] = [Sort::Name, Sort::Size, Sort::Year, Sort::Maker];

    fn code(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Size => "size",
            Sort::Year => "year",
            Sort::Maker => "maker",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Sort::Name => "Name",
            Sort::Size => tr!("Size", "Größe"),
            Sort::Year => tr!("Year", "Jahr"),
            Sort::Maker => tr!("Maker", "Hersteller"),
        }
    }
}

/// Sorts 'list' by 'key'; what has none goes to the end in both directions, equal ones keep their order
fn sort_by<K: Ord>(list: &mut Vec<usize>, down: bool, key: impl Fn(usize) -> Option<K>) {
    let mut with: Vec<(Option<K>, usize)> = list.iter().map(|&i| (key(i), i)).collect();
    with.sort_by(|(a, _), (b, _)| match (a, b) {
        (Some(a), Some(b)) if down => b.cmp(a),
        (Some(a), Some(b)) => a.cmp(b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    *list = with.into_iter().map(|(_, i)| i).collect();
}

/// The check of the target folder: running, or its result
struct Check {
    generation: u64,
    done: Arc<std::sync::atomic::AtomicUsize>,
    all: usize,
    result: Option<Vec<check::Folder>>,
}

/// The window with the tables that belong together
struct Grouping {
    list: Vec<GroupRow>,
    filter: String,
    suggestions: bool,
}

struct GroupRow {
    /// First the tables that belong together for sure ('sure'), then the ones that may
    tables: Vec<GroupTable>,
    sure: bool,
    main: usize,
    /// No other table is just as good as the main table, or the user has chosen it
    clear: bool,
}

struct GroupTable {
    vpx: PathBuf,
    rom: String,
    /// Belongs to the group for sure
    sure: bool,
    ticked: bool,
}

impl GroupRow {
    fn sure_count(&self) -> usize {
        self.tables.iter().filter(|t| t.sure).count()
    }
    fn name(&self, k: usize) -> String {
        self.tables[k].vpx.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

struct App {
    // configuration (the paths and switches are those of the profile in use)
    profiles: profile::Profiles,
    /// The button to delete the profile was pressed once
    profile_delete: bool,
    sort: Sort,
    sort_down: bool,
    /// Look for a newer version at the start
    ask_news: bool,
    /// The newer version there is
    newer: Option<String>,
    source: String,
    target: String,
    vpx_exe: String,
    popper_db: String,
    media_path: String,
    /// The PinMAME folder (with roms, nvram, altsound, altcolor); empty: VPinMAME beside the VPX exe
    pinmame_path: String,
    /// The PuP packs (PinUPSystem\PUPVideos)
    pup_path: String,
    /// The installation of VPin Studio
    studio_path: String,
    vpmu_path: String,
    /// The names of the media types in the target, for all profiles
    names: media_names::Names,
    /// The window to change them: the names being edited, and whether the media that are there get them too
    names_edit: Option<(media_names::Names, bool)>,
    renaming: bool,
    opts: plan::Options,
    saved_config: String,
    media: Scanned<MediaIndex>,
    pinmame: Scanned<PinMame>,
    pup: Scanned<PupIndex>,
    vpmu: Scanned<Vpmu>,
    studio: Scanned<Arc<studio::Studio>>,
    /// What the scripts of the source tables tell (table name lower case)
    scripts: HashMap<String, ScriptInfo>,
    scripts_gen: u64,
    scripts_busy: bool,
    /// Tables read / to read
    scripts_progress: Arc<(std::sync::atomic::AtomicUsize, std::sync::atomic::AtomicUsize)>,
    // source folder
    sources: Vec<SourceTable>,
    source_for: String,
    source_gen: u64,
    source_scanning: bool,
    source_err: Option<String>,
    filter_src: String,
    /// Show only the migrated tables with news in the source (light green)
    only_news: bool,
    // target folder
    target_data: Option<Target>,
    target_for: String,
    target_gen: u64,
    target_scanning: bool,
    target_err: Option<String>,
    filter_tgt: String,
    // the database of the frontend (Popper, PinballX or PinballY)
    popper: HashMap<String, Game>,
    popper_for: String,
    popper_err: Option<String>,
    // background work
    scan_tx: Sender<ScanMsg>,
    scan_rx: Receiver<ScanMsg>,
    job_tx: Sender<copy::Job>,
    ev_rx: Receiver<copy::Event>,
    cancel: Arc<AtomicBool>,
    busy: Option<Busy>,
    /// Jobs sent to the worker and not finished yet
    outstanding: usize,
    pending: VecDeque<Pending>,
    /// The answer for all further conflicts of this batch (Some(overwrite)), when chosen
    pending_all: Option<bool>,
    pending_same: bool,
    /// Which table is in which folder
    links: links::Links,
    /// Selected source tables (indices into 'sources')
    selected: BTreeSet<usize>,
    /// Where a Shift click range starts
    anchor: Option<usize>,
    rubber: Option<Rubber>,
    /// The language of the user interface
    lang: lang::Lang,
    /// The look of the user interface: dark or light
    look: theme::Look,
    /// The wheels shown in the tooltips of the source tables (none: no picture)
    wheels: std::cell::RefCell<HashMap<PathBuf, Option<egui::TextureHandle>>>,
    /// The structures of target folders for their flyovers (none: being read)
    trees: std::cell::RefCell<HashMap<PathBuf, Option<tree::Tree>>>,
    /// The selected target folder
    sel_folder: Option<PathBuf>,
    /// The target folder the user wants to delete (the question is shown)
    delete_ask: Option<PathBuf>,
    /// The window with the paths is open
    setup: bool,
    /// The target folder shown in the info window
    info: Option<PathBuf>,
    /// The window with the check of the target folder
    check: Option<Check>,
    groups: Option<Grouping>,
    check_gen: u64,
    /// The target folder being moved to the recycle bin
    deleting: Option<PathBuf>,
    /// Opened folders of the target list
    expanded: std::collections::HashSet<PathBuf>,
    /// Migrated tables with something new in the source: table name (lower case) -> what
    updates: HashMap<String, Vec<String>>,
    /// Something changed that can change 'updates'
    updates_dirty: bool,
    updates_gen: u64,
    /// The switches 'updates' were made with
    updates_opts: plan::Options,
    log: Vec<(Color32, String)>,
    logo: Option<egui::TextureHandle>,
    metal: Option<metal::Metal>,
    ctx: egui::Context,
}

/// The settings: %APPDATA%\\vpx_migrator on Windows, ~/.config/vpx_migrator on Linux
fn config_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("vpx_migrator").join("gui.ini"))
}

/// Whether a target folder is up to date, from what is new for each of its tables (see App::table_news): Some(false) if
/// one of them has news, Some(true) if all are up to date, None if that is not known or there is no table
fn folder_state(news: &[Option<&[String]>]) -> Option<bool> {
    if news.iter().flatten().any(|n| !n.is_empty()) {
        return Some(false);
    }
    (!news.is_empty() && news.iter().all(|n| n.is_some())).then_some(true)
}

/// The color of a name in the target list, the same as in the source list
fn state_color(state: Option<bool>) -> Color32 {
    match state {
        Some(true) => theme::green(),
        Some(false) => theme::light_green(),
        None => theme::strong(),
    }
}

/// The lines of a tooltip on what is new in the source
fn news_lines(ui: &mut egui::Ui, head: &str, news: &[String]) {
    ui.label(RichText::new(head).color(theme::light_green()));
    for n in news {
        ui.label(RichText::new(format!("  {n}")).color(theme::light_green()));
    }
}

/// Whether 'p' is a program: an .exe on Windows, an executable file on Linux
fn is_program(p: &Path) -> bool {
    if !p.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(any(windows, unix)))]
    {
        true
    }
}

/// Size in German notation
fn size(bytes: u64) -> String {
    let b = bytes as f64;
    let text = if b >= 1073741824.0 {
        format!("{:.2} GB", b / 1073741824.0)
    } else if b >= 1048576.0 {
        format!("{:.1} MB", b / 1048576.0)
    } else if b >= 1024.0 || bytes == 0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    };
    text.replace('.', ",")
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let (scan_tx, scan_rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (job_tx, ev_rx) = copy::spawn(cancel.clone(), ctx.clone());
        let mut app = Self {
            profiles: profile::Profiles::read("", Default::default()),
            profile_delete: false,
            sort: Sort::Name,
            sort_down: false,
            ask_news: true,
            newer: None,
            source: String::new(),
            target: String::new(),
            vpx_exe: String::new(),
            popper_db: String::new(),
            media_path: String::new(),
            pinmame_path: String::new(),
            pup_path: String::new(),
            studio_path: String::new(),
            vpmu_path: String::new(),
            names: media_names::standard(),
            names_edit: None,
            renaming: false,
            opts: plan::Options::default(),
            saved_config: String::new(),
            media: Scanned::default(),
            pinmame: Scanned::default(),
            pup: Scanned::default(),
            vpmu: Scanned::default(),
            studio: Scanned::default(),
            scripts: HashMap::new(),
            scripts_gen: 0,
            scripts_busy: false,
            scripts_progress: Default::default(),
            sources: Vec::new(),
            source_for: String::new(),
            source_gen: 0,
            source_scanning: false,
            source_err: None,
            filter_src: String::new(),
            only_news: false,
            target_data: None,
            target_for: String::new(),
            target_gen: 0,
            target_scanning: false,
            target_err: None,
            filter_tgt: String::new(),
            popper: HashMap::new(),
            popper_for: String::new(),
            popper_err: None,
            scan_tx,
            scan_rx,
            job_tx,
            ev_rx,
            cancel,
            busy: None,
            outstanding: 0,
            pending: VecDeque::new(),
            pending_all: None,
            pending_same: false,
            links: links::Links::load(config_file().map(|f| f.with_file_name("links.tsv"))),
            selected: BTreeSet::new(),
            anchor: None,
            rubber: None,
            sel_folder: None,
            lang: lang::Lang::system(),
            look: theme::Look::Dark,
            wheels: Default::default(),
            trees: Default::default(),
            delete_ask: None,
            setup: false,
            info: None,
            check: None,
            groups: None,
            check_gen: 0,
            deleting: None,
            expanded: Default::default(),
            updates: HashMap::new(),
            updates_dirty: true,
            updates_gen: 0,
            updates_opts: plan::Options::default(),
            log: Vec::new(),
            logo: None,
            metal: None,
            ctx: ctx.clone(),
        };
        if let Some(text) = config_file().and_then(|f| std::fs::read_to_string(f).ok()) {
            for line in text.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                match k {
                    "source" => app.source = v.into(),
                    "target" => app.target = v.into(),
                    "vpx_exe" => app.vpx_exe = v.into(),
                    "popper_db" => app.popper_db = v.into(),
                    "media" => app.media_path = v.into(),
                    "pinmame" => app.pinmame_path = v.into(),
                    "pupvideos" => app.pup_path = v.into(),
                    "vpin_studio" => app.studio_path = v.into(),
                    "vpmu_roms" => app.vpmu_path = v.into(),
                    "sort" => app.sort = Sort::ALL.into_iter().find(|s| s.code() == v).unwrap_or(app.sort),
                    "sort_down" => app.sort_down = v == "1",
                    "ask_news" => app.ask_news = v == "1",
                    "lang" => app.lang = lang::Lang::from_code(v).unwrap_or(app.lang),
                    "theme" => app.look = theme::Look::from_code(v).unwrap_or(app.look),
                    // up to 0.2: the ROM folder, VPinMAME\roms
                    "roms" if app.pinmame_path.is_empty() && !v.is_empty() => {
                        let p = Path::new(v);
                        let is_roms = p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("roms") || n.eq_ignore_ascii_case("rom"));
                        app.pinmame_path = if is_roms { p.parent().map(|d| d.display().to_string()).unwrap_or_default() } else { v.into() };
                    }
                    _ => {
                        if let Some(i) = media_names::KEYS.iter().position(|key| *key == k) {
                            app.names[i] = v.trim().into();
                        }
                        for (key, value) in app.opts.fields() {
                            if key == k {
                                *value = v == "1";
                            }
                        }
                    }
                }
            }
            // changed by hand to something that cannot be a file name
            if (0..MEDIA.len()).any(|i| media_names::problem(&app.names, i).is_some_and(|(bad, _)| bad)) {
                app.names = media_names::standard();
            }
            app.profiles = profile::Profiles::read(&text, app.profile_settings());
        }
        lang::set(app.lang);
        theme::apply(ctx, app.look);
        app.saved_config = app.config_text();
        // nothing works without these two, so a first start begins with the setup
        app.setup = app.source.trim().is_empty() || app.target.trim().is_empty();
        app.look_for_news();
        app
    }

    /// Asks in the background whether there is a newer version, if that is wanted
    fn look_for_news(&self) {
        if !self.ask_news {
            return;
        }
        let (tx, ctx) = (self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Some(v) = news::ask() {
                let _ = tx.send(ScanMsg::Newer(v));
                ctx.request_repaint();
            }
        });
    }

    /// The paths (in the order of profile::KEYS) and switches of the profile in use
    fn profile_settings(&self) -> profile::Settings {
        let paths = [&self.source, &self.target, &self.vpx_exe, &self.popper_db, &self.media_path, &self.pinmame_path, &self.pup_path, &self.studio_path, &self.vpmu_path].map(|p| p.trim().to_string());
        profile::Settings { paths, opts: self.opts.clone() }
    }

    fn set_profile_settings(&mut self, s: profile::Settings) {
        [self.source, self.target, self.vpx_exe, self.popper_db, self.media_path, self.pinmame_path, self.pup_path, self.studio_path, self.vpmu_path] = s.paths;
        self.opts = s.opts;
        self.profile_delete = false;
    }

    fn switch_profile(&mut self, i: usize) {
        if i != self.profiles.active {
            let old = self.profile_settings();
            let new = self.profiles.switch(i, old);
            self.set_profile_settings(new);
        }
    }

    fn config_text(&self) -> String {
        let settings = self.profile_settings();
        let mut text: String = profile::KEYS.iter().zip(&settings.paths).map(|(k, v)| format!("{k}={v}\n")).collect();
        text += &self.profiles.text(&settings);
        text += &format!("sort={}\nsort_down={}\n", self.sort.code(), if self.sort_down { 1 } else { 0 });
        text += &format!("ask_news={}\n", if self.ask_news { 1 } else { 0 });
        text += &format!("lang={}\ntheme={}\n", self.lang.code(), self.look.code());
        for (k, v) in media_names::KEYS.iter().zip(&self.names) {
            text += &format!("{k}={v}\n");
        }
        let mut opts = self.opts.clone();
        for (k, v) in opts.fields() {
            text += &format!("{k}={}\n", if *v { 1 } else { 0 });
        }
        text
    }

    fn save_config(&mut self) {
        let text = self.config_text();
        if text != self.saved_config {
            if let Some(f) = config_file() {
                if let Some(dir) = f.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(f, &text);
            }
            self.saved_config = text;
        }
    }

    fn msg(&mut self, color: Color32, text: impl Into<String>) {
        self.log.push((color, text.into()));
        if self.log.len() > 500 {
            self.log.drain(..100);
        }
    }

    // ---------- reading the folders ----------

    fn scan_source(&mut self) {
        self.source_gen += 1;
        self.source_scanning = true;
        let (generation, dir, tx) = (self.source_gen, PathBuf::from(self.source.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Source(generation, scan::scan_source(&dir)));
        });
    }

    fn scan_target(&mut self) {
        self.trees.borrow_mut().clear();
        self.target_gen += 1;
        self.target_scanning = true;
        let (generation, dir, tx) = (self.target_gen, PathBuf::from(self.target.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Target(generation, scan::scan_target(&dir)));
        });
    }

    fn scan_media(&mut self) {
        let (generation, dir, tx) = (self.media.start(), PathBuf::from(self.media_path.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Media(generation, scan::scan_media(&dir)));
        });
    }

    /// The ROM folder in use: the one set, else VPinMAME\roms beside the VPX exe
    fn pinmame_dir(&self) -> Option<PathBuf> {
        let set = self.pinmame_path.trim();
        if set.is_empty() { scan::default_pinmame_dir(Path::new(self.vpx_exe.trim())) } else { Some(PathBuf::from(set)) }
    }

    fn scan_pup(&mut self) {
        let (generation, dir, tx) = (self.pup.start(), PathBuf::from(self.pup_path.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Pup(generation, scan::scan_pup(&dir)));
        });
    }

    fn scan_vpmu(&mut self) {
        let (generation, dir, tx) = (self.vpmu.start(), PathBuf::from(self.vpmu_path.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Vpmu(generation, scan::scan_vpmu(&dir)));
        });
    }

    fn scan_studio(&mut self) {
        let (generation, dir, tx) = (self.studio.start(), PathBuf::from(self.studio_path.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Studio(generation, studio::read(&dir).map(Arc::new)));
        });
    }

    /// Reads the scripts of all source tables in the background (unchanged ones come from a cache file)
    fn scan_scripts(&mut self) {
        self.scripts_gen += 1;
        self.scripts_busy = true;
        let tables: Vec<(String, PathBuf)> = self.sources.iter().map(|t| (t.stem.to_lowercase(), t.vpx.clone())).collect();
        let progress = Arc::new((std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(tables.len())));
        self.scripts_progress = progress.clone();
        let (generation, tx, ctx) = (self.scripts_gen, self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut cache = script::Cache::load(config_file().map(|f| f.with_file_name("scripts.tsv")));
            let mut out = HashMap::new();
            for (key, vpx) in tables {
                out.insert(key, cache.get(&vpx));
                progress.0.fetch_add(1, Ordering::Relaxed);
            }
            cache.save();
            let _ = tx.send(ScanMsg::Scripts(generation, out));
            ctx.request_repaint();
        });
    }

    fn scan_pinmame(&mut self) {
        let Some(dir) = self.pinmame_dir() else { return };
        let (generation, tx) = (self.pinmame.start(), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::PinMame(generation, scan::scan_pinmame(&dir)));
        });
    }

    /// Starts reading a folder whose path has changed, and the database of the frontend
    fn follow_paths(&mut self) {
        let s = self.source.trim().to_string();
        if s != self.source_for {
            self.source_for = s.clone();
            self.sources.clear();
            self.groups = None;
            // the selection holds places in the old list, the news were those of the old tables
            self.selected.clear();
            self.anchor = None;
            self.rubber = None;
            self.updates.clear();
            self.updates_gen += 1;
            self.updates_dirty = true;
            self.source_err = None;
            self.source_scanning = false;
            self.source_gen += 1;
            if Path::new(&s).is_dir() {
                self.scan_source();
            }
        }
        let t = self.target.trim().to_string();
        if t != self.target_for {
            self.target_for = t.clone();
            self.target_data = None;
            // nothing may point into the old target any more
            self.sel_folder = None;
            self.info = None;
            self.delete_ask = None;
            self.check = None;
            self.groups = None;
            self.expanded.clear();
            self.updates.clear();
            self.updates_gen += 1;
            self.updates_dirty = true;
            self.target_err = None;
            self.target_scanning = false;
            self.target_gen += 1;
            if Path::new(&t).is_dir() {
                self.scan_target();
            }
        }
        let m = self.media_path.trim().to_string();
        if self.media.new_path(&m) && !m.is_empty() {
            self.scan_media();
        }
        let pm = format!("{}|{}", self.pinmame_path.trim(), self.vpx_exe.trim());
        if self.pinmame.new_path(&pm) {
            self.scan_pinmame();
        }
        let pup = self.pup_path.trim().to_string();
        if self.pup.new_path(&pup) && !pup.is_empty() {
            self.scan_pup();
        }
        let vpmu = self.vpmu_path.trim().to_string();
        if self.vpmu.new_path(&vpmu) {
            self.updates_dirty = true;
            if !vpmu.is_empty() {
                self.scan_vpmu();
            }
        }
        let studio = self.studio_path.trim().to_string();
        if self.studio.new_path(&studio) {
            self.updates_dirty = true;
            if !studio.is_empty() {
                self.scan_studio();
            }
        }
        let db = self.popper_db.trim().to_string();
        if db != self.popper_for {
            self.popper_for = db.clone();
            self.popper.clear();
            self.popper_err = None;
            if Path::new(&db).is_file() {
                match scan::read_games(Path::new(&db)) {
                    Ok(games) => {
                        self.popper = games;
                        self.updates_dirty = true;
                    }
                    Err(e) => self.popper_err = Some(e),
                }
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(m) = self.scan_rx.try_recv() {
            match m {
                ScanMsg::Source(g, r) if g == self.source_gen => {
                    self.source_scanning = false;
                    match r {
                        Ok(t) => {
                            self.sources = t;
                            self.selected.clear();
                            self.anchor = None;
                            self.rubber = None;
                            self.scan_scripts();
                        }
                        Err(e) => self.source_err = Some(e),
                    }
                    self.updates_dirty = true;
                }
                ScanMsg::Target(g, r) if g == self.target_gen => {
                    self.target_scanning = false;
                    match r {
                        Ok(t) => {
                            self.target_data = Some(t);
                            self.prune_links();
                        }
                        Err(e) => self.target_err = Some(e),
                    }
                    self.updates_dirty = true;
                }
                ScanMsg::Tree(folder, tree) => {
                    self.trees.borrow_mut().insert(folder, Some(tree));
                }
                ScanMsg::Deleted(folder, r) => {
                    self.deleting = None;
                    match r {
                        Ok(()) => self.forget_folder(&folder),
                        Err(e) => self.msg(theme::red(), trf!("✖ \"{}\" not deleted: {e}", "✖ „{}“ nicht gelöscht: {e}", folder.display())),
                    }
                }
                ScanMsg::Media(g, r) => {
                    self.media.receive(g, r);
                    self.updates_dirty = true;
                }
                ScanMsg::PinMame(g, r) => {
                    self.pinmame.receive(g, r);
                    self.updates_dirty = true;
                }
                ScanMsg::Pup(g, r) => {
                    self.pup.receive(g, r);
                    self.updates_dirty = true;
                }
                ScanMsg::Vpmu(g, r) => {
                    self.vpmu.receive(g, r);
                    self.updates_dirty = true;
                }
                ScanMsg::Studio(g, r) => {
                    self.studio.receive(g, r);
                    self.updates_dirty = true;
                }
                ScanMsg::Scripts(g, s) if g == self.scripts_gen => {
                    self.scripts = s;
                    self.scripts_busy = false;
                    self.updates_dirty = true;
                }
                ScanMsg::Updates(g, u) if g == self.updates_gen => self.updates = u,
                ScanMsg::Renamed(r) => self.media_renamed(r),
                ScanMsg::Newer(v) => self.newer = Some(v),
                ScanMsg::Check(g, folders) => {
                    if let Some(c) = self.check.as_mut().filter(|c| c.generation == g) {
                        c.result = Some(folders);
                    }
                }
                _ => {} // an older reading, the path has changed since
            }
        }
        while let Ok(e) = self.ev_rx.try_recv() {
            match e {
                copy::Event::Started { table, total } => self.busy = Some(Busy { table, total, done: 0, file: String::new() }),
                copy::Event::Progress { done, file } => {
                    if let Some(b) = &mut self.busy {
                        b.done = done;
                        b.file = file;
                    }
                }
                copy::Event::Done { table, dest, copied, skipped } => {
                    self.finish_job();
                    let folder = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let mut text = if copied == 1 { trf!("✔ {table}  →  {folder}   (1 file copied", "✔ {table}  →  {folder}   (1 Datei kopiert") } else { trf!("✔ {table}  →  {folder}   ({copied} files copied", "✔ {table}  →  {folder}   ({copied} Dateien kopiert") };
                    if skipped > 0 {
                        text += &trf!(", {skipped} skipped", ", {skipped} übersprungen");
                    }
                    text.push(')');
                    self.msg(theme::green(), text);
                    self.note_copied(&dest);
                    self.updates_dirty = true;
                }
                copy::Event::Failed { table, error } => {
                    self.finish_job();
                    self.msg(theme::red(), format!("✖ {table}: {error}"));
                }
                copy::Event::Cancelled { table } => {
                    self.finish_job();
                    self.msg(theme::orange(), trf!("Cancelled: {table}", "Abgebrochen: {table}"));
                }
            }
        }
    }

    fn finish_job(&mut self) {
        // the copied files change the structure of the folders
        self.trees.borrow_mut().clear();
        self.busy = None;
        self.outstanding = self.outstanding.saturating_sub(1);
        self.prune_links();
    }

    /// Forgets noted tables that are not in their folder (a copy cancelled, a folder deleted),
    /// when nothing is being copied; only for folders in the current target folder
    fn prune_links(&mut self) {
        if self.outstanding > 0 || !self.pending.is_empty() {
            return;
        }
        let (Some(target), root) = (&self.target_data, PathBuf::from(self.target.trim())) else { return };
        self.links.retain(|src, l| !l.folder.starts_with(&root) || target.has(&l.folder, &links::vpx_name(src)));
    }

    /// Whether table file 'vpx' (lower case) is - or would become - the main table of 'folder':
    /// the noted one, else in a folder of an older version the table named like the folder or the first
    fn is_main(&self, folder: &Path, vpx: &str) -> bool {
        if let Some(m) = self.links.main_of(folder) {
            return m == vpx;
        }
        let Some(f) = self.target_data.as_ref().and_then(|t| t.folders.iter().find(|f| f.path == folder)) else { return true };
        let tables: Vec<String> = f.tables.iter().map(|t| t.to_lowercase()).collect();
        let named = format!("{}.vpx", f.name.to_lowercase());
        match tables.iter().find(|t| **t == named).or(tables.first()) {
            Some(main) => main == vpx,
            None => true,
        }
    }

    /// Where a source table was migrated to, and whether it is the main table there
    fn placement(&self, t: &SourceTable) -> Option<(PathBuf, bool)> {
        let target = self.target_data.as_ref()?;
        let name = links::vpx_name(&t.vpx);
        if let Some(l) = self.links.get(&t.vpx) {
            if target.has(&l.folder, &name) {
                return Some((l.folder.clone(), l.main));
            }
        }
        let folder = target.vpx_names.get(&name)?.clone();
        let main = self.is_main(&folder, &name);
        Some((folder, main))
    }

    /// Puts a folder that was just filled into the target list (without reading the whole target folder again)
    fn note_copied(&mut self, dest: &Path) {
        let Some(target) = &mut self.target_data else { return };
        if dest.parent().map(|p| p.to_path_buf()) != Some(PathBuf::from(self.target.trim())) {
            return;
        }
        let mut tables: Vec<String> = std::fs::read_dir(dest)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().ends_with(".vpx")).collect())
            .unwrap_or_default();
        tables.sort_by_cached_key(|t| t.to_lowercase());
        for t in &tables {
            target.vpx_names.insert(t.to_lowercase(), dest.to_path_buf());
            target.pairs.insert((dest.to_path_buf(), t.to_lowercase()));
        }
        match target.folders.iter_mut().find(|f| f.path == dest) {
            Some(f) => f.tables = tables,
            None => {
                let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                target.folders.push(TargetFolder { name, path: dest.to_path_buf(), tables });
                target.folders.sort_by_cached_key(|f| f.name.to_lowercase());
            }
        }
    }

    /// The wheel picture of a table as a texture: read once, made small (none: not readable)
    fn wheel_texture(&self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        let mut cache = self.wheels.borrow_mut();
        cache
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
                // twice the size shown, for sharp pictures on screens with scaling
                let img = img.thumbnail(160, 160).to_rgba8();
                let image = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                Some(ctx.load_texture(format!("wheel:{}", path.display()), image, egui::TextureOptions::LINEAR))
            })
            .clone()
    }

    /// Shows what is in a target folder with 'show'; while it is read in the background, a spinner
    fn with_tree(&self, ui: &mut egui::Ui, folder: &Path, show: impl FnOnce(&mut egui::Ui, &tree::Tree)) {
        let mut trees = self.trees.borrow_mut();
        if let Some(Some(t)) = trees.get(folder) {
            show(ui, t);
            return;
        }
        if !trees.contains_key(folder) {
            trees.insert(folder.to_path_buf(), None);
            let (tx, ctx, path) = (self.scan_tx.clone(), ui.ctx().clone(), folder.to_path_buf());
            std::thread::spawn(move || {
                let tree = tree::load(&path, size);
                let _ = tx.send(ScanMsg::Tree(path, tree));
                ctx.request_repaint();
            });
        }
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(tr!("reading ...", "lese ...")).color(theme::yellow()));
        });
    }

    /// The flyover of a target folder: only the number of its files and their total size
    fn folder_flyover(&self, ui: &mut egui::Ui, folder: &Path) {
        ui.set_max_width(620.0);
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        ui.label(RichText::new(name).strong().color(theme::strong()));
        self.with_tree(ui, folder, |ui, t| {
            ui.label(RichText::new(format!("{} · {}", tree::files_text(t.files), size(t.size))).color(theme::text()));
        });
    }

    /// The info window of a target folder: all its subfolders and files with their sizes
    fn info_window(&mut self, ctx: &egui::Context) {
        let Some(folder) = self.info.clone() else { return };
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut open = true;
        // Escape first closes a menu or a question
        let covered = self.delete_ask.is_some() || !self.pending.is_empty() || egui::Popup::is_any_open(ctx);
        egui::Window::new(RichText::new(name).strong().color(theme::orange()))
            .id(Id::unique("info"))
            .open(&mut open)
            .collapsible(false)
            .default_size([640.0, 460.0])
            .min_size([320.0, 200.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.label(RichText::new(folder.display().to_string()).color(theme::gray()));
                self.with_tree(ui, &folder, |ui, t| {
                    ui.label(RichText::new(format!("{} · {}", tree::files_text(t.files), size(t.size))).color(theme::text()));
                    ui.separator();
                    if t.lines.is_empty() {
                        ui.label(RichText::new(tr!("the folder is empty", "der Folder ist leer")).color(theme::orange()));
                    }
                    let row_h = ui.text_style_height(&egui::TextStyle::Body);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    egui::ScrollArea::vertical().id_salt(&folder).auto_shrink([false, false]).show_rows(ui, row_h, t.lines.len(), |ui, range| {
                        for l in &t.lines[range] {
                            info_line(ui, l, row_h);
                        }
                    });
                });
            });
        if !open || (!covered && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.info = None;
        }
    }

    // ---------- deleting a target folder ----------

    /// The source tables that were migrated into 'folder'
    fn tables_in(&self, folder: &Path) -> Vec<String> {
        self.sources.iter().filter(|t| self.placement(t).is_some_and(|(f, _)| f == folder)).map(|t| t.stem.clone()).collect()
    }

    /// Moves a target folder with all it holds to the recycle bin (in the background)
    fn delete_folder(&mut self, folder: PathBuf) {
        self.deleting = Some(folder.clone());
        self.msg(theme::cyan(), trf!("Deleting folder \"{}\" ...", "Lösche Folder „{}“ ...", folder.display()));
        let (tx, ctx) = (self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = trash::delete(&folder).map_err(|e| e.to_string());
            let r = if r.is_ok() && folder.exists() { Err(tr!("the folder is still there", "der Folder ist noch da").to_string()) } else { r };
            let _ = tx.send(ScanMsg::Deleted(folder, r));
            ctx.request_repaint();
        });
    }

    /// After a folder is deleted: its tables are no longer migrated and not marked in the source
    fn forget_folder(&mut self, folder: &Path) {
        let unmarked = self.tables_in(folder);
        if let Some(target) = &mut self.target_data {
            target.folders.retain(|f| f.path != folder);
            target.vpx_names.retain(|_, f| f != folder);
            target.pairs.retain(|(f, _)| f != folder);
        }
        self.links.retain(|_, l| l.folder != folder);
        self.expanded.remove(folder);
        if self.info.as_deref() == Some(folder) {
            self.info = None;
        }
        if self.sel_folder.as_deref() == Some(folder) {
            self.sel_folder = None;
        }
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.msg(theme::green(), trf!("✔ Folder \"{name}\" moved to the recycle bin", "✔ Folder „{name}“ in den Papierkorb verschoben"));
        if !unmarked.is_empty() {
            self.msg(theme::gray(), trf!("     no longer marked as migrated: {}", "     nicht mehr als migriert markiert: {}", unmarked.join(", ")));
        }
        self.updates_dirty = true;
        // a table of the same name in another folder counts again
        self.scan_target();
    }

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(folder) = self.delete_ask.clone() else { return };
        let files: Vec<String> = self.target_data.as_ref().and_then(|t| t.folders.iter().find(|f| f.path == folder)).map(|f| f.tables.clone()).unwrap_or_default();
        let marked = self.tables_in(&folder);
        let mut choice = None;
        egui::Modal::new(Id::unique("delete")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            theme::heading(ui, tr!("Delete folder?", "Folder löschen?"), theme::red());
            ui.label(RichText::new(folder.display().to_string()).strong().color(theme::strong()));
            ui.label(RichText::new(tr!("The folder is moved to the recycle bin with everything in it (tables, backglass, media, ROMs, PuP pack ...).", "Der Folder wird mit allem, was darin liegt (Tische, Backglass, Medien, ROMs, PuP-Pack ...), in den Papierkorb verschoben.")).color(theme::text()));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                if files.is_empty() {
                    ui.label(RichText::new(tr!("  no table file in it", "  keine Tischdatei darin")).color(theme::gray()));
                }
                for t in &files {
                    ui.label(RichText::new(format!("  • {t}")).color(theme::yellow()));
                }
                if !marked.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr!("No longer marked as migrated in the source:", "In der Quelle nicht mehr als migriert markiert:")).color(theme::text()));
                    for t in &marked {
                        ui.label(RichText::new(format!("  • {t}")).color(theme::green()));
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::button(ui, true, tr!("Move to recycle bin", "In den Papierkorb")) {
                    choice = Some(true);
                }
                if theme::button(ui, true, tr!("Cancel", "Abbrechen")) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    choice = Some(false);
                }
            });
        });
        if let Some(yes) = choice {
            self.delete_ask = None;
            if yes {
                self.delete_folder(folder);
            }
        }
    }

    // ---------- copying ----------

    /// What would be copied of table 't' into a folder named 'folder', as its main table or a side table
    fn plan_for(&self, t: &SourceTable, folder: &str, main: bool) -> plan::Plan {
        let key = t.stem.to_lowercase();
        let sources = plan::Sources { game: self.popper.get(&key), script: self.scripts.get(&key), media: self.media.data.as_ref(), pinmame: self.pinmame.data.as_ref(), pup: self.pup.data.as_ref(), vpmu: self.vpmu.data.as_ref(), studio: self.studio.data.as_ref(), names: Some(&self.names) };
        plan::plan(t, folder, main, sources, &self.opts)
    }

    /// The folder a table gets of its own
    fn own_folder(&self, t: &SourceTable) -> PathBuf {
        Path::new(self.target.trim()).join(scan::folder_name(&t.stem))
    }

    /// Migrates a table into folder 'dest' (asks first if files are there already).
    /// The first table of a folder becomes its main table, the others are side tables.
    fn request_copy(&mut self, index: usize, dest: PathBuf) {
        let Some(t) = self.sources.get(index) else { return };
        let name = links::vpx_name(&t.vpx);
        let main = match self.links.get(&t.vpx) {
            Some(l) if l.folder == dest => l.main,
            _ => self.is_main(&dest, &name),
        };
        let folder = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let plan = self.plan_for(t, &folder, main);
        let files: Vec<(PathBuf, PathBuf)> = plan.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
        let conflicts: Vec<String> = files.iter().filter(|(_, rel)| dest.join(rel).exists()).map(|(_, rel)| rel.display().to_string()).collect();
        let (table, source_vpx) = (t.stem.clone(), t.vpx.clone());
        // noted now, so that the next table of a batch into the same folder knows it is not the main table
        let old_link = self.links.set(&source_vpx, Link { folder: dest.clone(), main });
        if !main {
            self.msg(theme::gray(), trf!("     {table}: further table in \"{folder}\" – backglass, .info and media named \"{table}\"", "     {table}: weiterer Tisch in „{folder}“ – Backglass, .info und Medien unter „{table}“"));
        }
        let job = copy::Job { table: table.clone(), files, aliases: plan.aliases, info: plan.info, dest, overwrite: false };
        if conflicts.is_empty() {
            self.send_job(job);
        } else {
            self.pending.push_back(Pending { job, conflicts, source_vpx, old_link });
        }
        for n in plan.notes {
            self.msg(theme::gray(), format!("     {table}: {n}"));
        }
        for m in plan.missing {
            self.msg(theme::orange(), format!("     {table}: {m}"));
        }
    }

    /// A new batch of tables: the answers to conflicts start fresh
    fn new_batch(&mut self, n: usize) {
        if n > 1 {
            self.pending_all = None;
            self.pending_same = false;
        }
    }

    /// Migrates several tables into one folder; the first of a new folder becomes its main table
    fn request_batch(&mut self, tables: Vec<usize>, dest: PathBuf) {
        self.new_batch(tables.len());
        for i in tables {
            self.request_copy(i, dest.clone());
        }
    }

    /// Tables for "Neuer Folder": each gets a folder of its own
    fn drop_on_new(&mut self, tables: Vec<usize>) {
        self.new_batch(tables.len());
        for i in tables {
            if let Some(t) = self.sources.get(i) {
                let dest = self.own_folder(t);
                self.request_copy(i, dest);
            }
        }
    }

    fn send_job(&mut self, job: copy::Job) {
        let folder = job.dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (table, is_new) = (job.table.clone(), !job.dest.exists());
        if self.job_tx.send(job).is_ok() {
            self.outstanding += 1;
            let what = if is_new { tr!("new folder", "neuer Folder") } else { "Folder" };
            self.msg(theme::cyan(), format!("{table}  →  {what} '{folder}'"));
        } else {
            self.msg(theme::red(), tr!("The copying no longer runs – please restart the program.", "Der Kopier-Vorgang läuft nicht mehr – bitte das Programm neu starten."));
        }
    }

    fn conflict_dialog(&mut self, ctx: &egui::Context) {
        if self.pending.is_empty() {
            return;
        }
        // the same answer as before for all of the batch
        if let Some(overwrite) = self.pending_all {
            while let Some(mut p) = self.pending.pop_front() {
                p.job.overwrite = overwrite;
                self.send_job(p.job);
            }
            self.pending_all = None;
            return;
        }
        let more = self.pending.len() - 1;
        let Some(p) = self.pending.front() else { return };
        let mut choice = None;
        let folder = p.job.dest.display().to_string();
        let mut same = self.pending_same;
        egui::Modal::new(Id::unique("conflict")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            theme::heading(ui, tr!("Files already there", "Dateien schon vorhanden"), theme::orange());
            ui.label(RichText::new(&p.job.table).strong().color(theme::strong()));
            ui.label(RichText::new(trf!("Already in {folder}:", "In {folder} gibt es schon:")).color(theme::text()));
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for c in &p.conflicts {
                    ui.label(RichText::new(format!("  • {c}")).color(theme::yellow()));
                }
            });
            ui.add_space(6.0);
            if more > 0 {
                ui.checkbox(&mut same, trf!("the same for the {more} further tables", "für die {more} weiteren Tische genauso"));
            }
            ui.horizontal(|ui| {
                if theme::button(ui, true, tr!("Overwrite", "Überschreiben")) {
                    choice = Some(Some(true));
                }
                if p.conflicts.len() < p.job.files.len() && theme::button(ui, true, tr!("Copy only missing", "Nur fehlende kopieren")) {
                    choice = Some(Some(false));
                }
                if theme::button(ui, true, tr!("Cancel", "Abbrechen")) {
                    choice = Some(None);
                }
            });
        });
        self.pending_same = same;
        if let Some(c) = choice {
            let all = same && more > 0;
            let mut answered = vec![self.pending.pop_front().expect("pending")];
            if all {
                answered.extend(self.pending.drain(..));
            }
            for mut p in answered {
                match c {
                    Some(overwrite) => {
                        p.job.overwrite = overwrite;
                        self.send_job(p.job);
                    }
                    None => {
                        self.links.restore(&p.source_vpx, p.old_link);
                        self.msg(theme::gray(), trf!("Not copied: {}", "Nicht kopiert: {}", p.job.table));
                    }
                }
            }
            if self.pending.is_empty() {
                self.pending_same = false;
            }
        }
    }

    // ---------- the parts of the window ----------

    fn header(&mut self, ui: &mut egui::Ui) {
        let center = ui.max_rect().center().x;
        let row = ui.horizontal(|ui| {
            let logo = self.logo.get_or_insert_with(|| {
                let (w, h, data) = theme::logo_rgba();
                let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
                ui.ctx().load_texture("logo", image, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)))
            });
            ui.image((logo.id(), egui::vec2(67.0, 67.0)));
            let title = ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                theme::title(ui, "VPX Migrator");
                let sub = trf!("Version {}   ·   VPX 10.8  →  VPX 10.9, one folder per table", "Version {}   ·   VPX 10.8  →  VPX 10.9, ein Ordner pro Tisch", env!("CARGO_PKG_VERSION"));
                ui.label(RichText::new(sub).size(11.0).color(theme::gray()));
                if let Some(v) = self.newer.as_ref().filter(|_| self.ask_news) {
                    let text = RichText::new(trf!("→ Version {v} is available", "→ Version {v} ist verfügbar")).size(12.0).strong().color(theme::orange());
                    let r = ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.on_hover_text(trf!("opens the download page in the browser:\n{}", "öffnet die Seite zum Herunterladen im Browser:\n{}", news::page())).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(news::page()));
                    }
                }
            });
            // where the title ends
            let title = title.response.rect.right();
            // the language, as in the VPX Optimizer, and the profile below it
            let right = ui.available_rect_before_wrap();
            let line = |top: f32| egui::Rect::from_min_max(egui::pos2(right.left(), right.top() + top), egui::pos2(right.right(), right.top() + top + 24.0));
            let mut below = ui.new_child(egui::UiBuilder::new().max_rect(line(37.0)).layout(egui::Layout::right_to_left(egui::Align::Center)));
            self.profile_box(&mut below);
            let mut above = ui.new_child(egui::UiBuilder::new().max_rect(line(6.0)).layout(egui::Layout::right_to_left(egui::Align::Center)));
            {
                let ui = &mut above;
                let mut l = self.lang;
                egui::ComboBox::from_id_salt("lang").selected_text(l.name()).show_ui(ui, |ui| {
                    for choice in [lang::Lang::English, lang::Lang::German] {
                        ui.selectable_value(&mut l, choice, choice.name());
                    }
                });
                if l != self.lang {
                    self.lang = l;
                    lang::set(l);
                    // the texts of the lists (what is new) are made again in the new language
                    self.updates_dirty = true;
                }
                // the look: dark (as the VPX Optimizer), light, blue or green
                let mut look = self.look;
                egui::ComboBox::from_id_salt("look").selected_text(look.name()).show_ui(ui, |ui| {
                    for choice in theme::Look::ALL {
                        ui.selectable_value(&mut look, choice, choice.name());
                    }
                });
                if look != self.look {
                    let old = std::mem::replace(&mut self.look, look);
                    theme::apply(ui.ctx(), look);
                    // the lines of the log keep their meaning in the new colors
                    for (color, _) in &mut self.log {
                        *color = theme::convert(*color, old, look);
                    }
                }
            }
            title
        });
        self.header_buttons(ui, row.response.rect, center, row.inner);
        theme::groove(ui);
    }

    /// The choice of the profile in the header
    fn profile_box(&mut self, ui: &mut egui::Ui) {
        let active = self.profiles.active;
        let mut choice = active;
        // as wide as the two boxes above
        let width = 2.0 * ui.spacing().combo_width + ui.spacing().item_spacing.x;
        egui::ComboBox::from_id_salt("profile")
            .selected_text(trf!("Profile: {}", "Profil: {}", self.profiles.name(active)))
            .width(width)
            .truncate()
            .show_ui(ui, |ui| {
                for i in 0..self.profiles.list.len() {
                    ui.selectable_value(&mut choice, i, self.profiles.name(i));
                }
                ui.separator();
                if ui.selectable_label(false, tr!("Manage ...", "Verwalten ...")).clicked() {
                    self.setup = true;
                }
            });
        self.switch_profile(choice);
    }

    /// The first line of the setup window: the profile whose paths are below, and its name
    fn profile_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let h = ui.spacing().interact_size.y;
            ui.allocate_ui_with_layout(Vec2::new(185.0, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(185.0);
                ui.label(RichText::new(tr!("Profile:", "Profil:")).strong().color(theme::cyan()));
            });
            let active = self.profiles.active;
            let r = ui.add(egui::TextEdit::singleline(&mut self.profiles.list[active].name).hint_text("Name").char_limit(60).desired_width(200.0));
            r.on_hover_text(tr!("The name of this profile. The paths below and the switches in the main window belong to it; change to another one at the top right of the main window.", "Der Name dieses Profils. Die Pfade darunter und die Schalter im Hauptfenster gehören dazu; gewechselt wird oben rechts im Hauptfenster."));
            let tip = tr!("a further profile, for another collection: it starts with a copy of these paths and switches", "ein weiteres Profil für eine andere Sammlung: es beginnt mit einer Kopie dieser Pfade und Schalter");
            if ui.add(egui::Button::new(RichText::new(tr!("+ New profile", "+ Neues Profil")).color(Color32::BLACK)).fill(theme::button_color())).on_hover_text(tip).clicked() {
                let current = self.profile_settings();
                self.profiles.add(current);
                self.profile_delete = false;
            }
            let more = self.profiles.list.len() > 1;
            let (text, fill) = if self.profile_delete { (tr!("Really delete?", "Wirklich löschen?"), theme::red()) } else { (tr!("Delete profile", "Profil löschen"), theme::button_color()) };
            let tip = tr!("deletes only these settings, no files", "löscht nur diese Einstellungen, keine Dateien");
            let r = ui.add_enabled(more, egui::Button::new(RichText::new(text).color(Color32::BLACK)).fill(fill)).on_hover_text(tip);
            if r.clicked() {
                if !self.profile_delete {
                    self.profile_delete = true;
                } else if let Some(s) = self.profiles.remove() {
                    self.set_profile_settings(s);
                }
            } else if self.profile_delete && r.clicked_elsewhere() {
                self.profile_delete = false;
            }
        });
        ui.separator();
    }

    /// The buttons for the setup window and the report in the middle of the header, further right when the title
    /// needs the place, and below each other in a small window
    fn header_buttons(&mut self, ui: &mut egui::Ui, row: egui::Rect, center: f32, title: f32) {
        let errors: Vec<String> = self.path_status().into_iter().filter(|(color, _)| *color == theme::red()).map(|(_, text)| text).collect();
        let size = Vec2::new(92.0, 30.0);
        // the boxes for the look, the language and the profile begin here
        let boxes = ui.max_rect().right() - 2.0 * ui.spacing().combo_width - ui.spacing().item_spacing.x;
        let both = 2.0 * size.x + 8.0;
        let (first, second) = if title + 10.0 + both + 10.0 <= boxes {
            let left = (center - both / 2.0).max(title + 10.0);
            let y = row.center().y - size.y / 2.0;
            (egui::pos2(left, y), egui::pos2(left + size.x + 8.0, y))
        } else {
            let left = (center - size.x / 2.0).max(title + 10.0);
            (egui::pos2(left, row.center().y - size.y - 2.0), egui::pos2(left, row.center().y + 2.0))
        };
        let fill = if errors.is_empty() { theme::button_color() } else { theme::red() };
        let button = egui::Button::new(RichText::new("⚙ Setup").size(15.0).color(Color32::BLACK)).fill(fill);
        // a ui of its own, so that the header keeps its height
        let rect = egui::Rect::from_min_size(first, size);
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(rect)).put(rect, button);
        // the paths are hidden now, so the button tells when one of them is wrong
        r = r.on_hover_text(if errors.is_empty() { tr!("The folders and programs", "Die Ordner und Programme").to_string() } else { errors.join("\n") });
        if r.clicked() {
            self.setup = !self.setup;
        }
        let ready = !self.sources.is_empty() && !self.reading();
        let button = egui::Button::new(RichText::new(tr!("Report ...", "Bericht ...")).size(15.0).color(Color32::BLACK)).fill(theme::button_color());
        let rect = egui::Rect::from_min_size(second, size);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        if !ready {
            child.disable();
        }
        let r = child.put(rect, button);
        if r.on_hover_text(tr!("saves a list of all source tables with their parts and what is missing (.html or .csv)", "speichert eine Liste aller Quell-Tische mit ihren Teilen und dem, was fehlt (.html oder .csv)")).clicked() {
            self.save_report();
        }
    }

    /// Whether each path is usable, in the order of the setup window
    fn path_status(&self) -> [(Color32, String); 9] {
        let src_status = if self.source.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.source_err {
            (theme::red(), format!("✖ {e}"))
        } else if !Path::new(self.source.trim()).is_dir() {
            (theme::red(), tr!("✖ folder not found", "✖ Ordner nicht gefunden").into())
        } else if self.source_scanning {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        } else if self.scripts_busy {
            let (done, all) = (self.scripts_progress.0.load(Ordering::Relaxed), self.scripts_progress.1.load(Ordering::Relaxed));
            (theme::yellow(), trf!("reading scripts {done}/{all}", "lese Scripts {done}/{all}"))
        } else {
            (theme::green(), trf!("✔ {} tables", "✔ {} Tische", self.sources.len()))
        };
        let tgt_status = if self.target.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.target_err {
            (theme::red(), format!("✖ {e}"))
        } else if !Path::new(self.target.trim()).is_dir() {
            (theme::red(), tr!("✖ folder not found", "✖ Ordner nicht gefunden").into())
        } else if let Some(t) = self.target_data.as_ref().filter(|_| !self.target_scanning) {
            (theme::green(), trf!("✔ {} folders", "✔ {} Folder", t.folders.len()))
        } else {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        };
        let exe = self.vpx_exe.trim();
        let exe_status = if exe.is_empty() {
            (theme::gray(), String::new())
        } else if !is_program(Path::new(exe)) {
            (theme::red(), tr!("✖ no program found", "✖ kein Programm gefunden").into())
        } else {
            (theme::green(), tr!("✔ found", "✔ gefunden").into())
        };
        let rom_status = if let Some(pm) = &self.pinmame.data {
            let from = if self.pinmame_path.trim().is_empty() { trf!(" (from {})", " (aus {})", pm.dir.display()) } else { String::new() };
            (theme::green(), format!("✔ {} ROMs, {} AltSound, {} AltColor{}{from}", pm.roms.len(), pm.altsound.len(), pm.altcolor.len(), if pm.aliases.is_empty() { String::new() } else { trf!(", {} aliases", ", {} Aliase", pm.aliases.len()) }))
        } else if let Some(e) = &self.pinmame.error {
            (theme::red(), format!("✖ {e}"))
        } else if self.pinmame.busy {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        } else {
            (theme::gray(), String::new())
        };
        let db_status = if self.popper_db.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.popper_err {
            (theme::red(), format!("✖ {e}"))
        } else if !Path::new(self.popper_db.trim()).is_file() {
            (theme::red(), tr!("✖ file not found", "✖ Datei nicht gefunden").into())
        } else {
            (theme::green(), trf!("✔ {} games", "✔ {} Spiele", self.popper.len()))
        };
        let pup_status = if self.pup_path.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.pup.error {
            (theme::red(), format!("✖ {e}"))
        } else if let Some(p) = &self.pup.data {
            (theme::green(), trf!("✔ {} PuP packs", "✔ {} PuP-Packs", p.packs.len()))
        } else {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        };
        let vpmu_status = if self.vpmu_path.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.vpmu.error {
            (theme::red(), format!("✖ {e}"))
        } else if let Some(v) = &self.vpmu.data {
            (theme::green(), format!("✔ {} ROMs", v.len()))
        } else {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        };
        let studio_status = if self.studio_path.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.studio.error {
            (theme::red(), format!("✖ {e}"))
        } else if let Some(s) = &self.studio.data {
            (theme::green(), trf!("✔ {} tables", "✔ {} Tische", s.len()))
        } else {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        };
        let media_status = if self.media_path.trim().is_empty() {
            (theme::gray(), String::new())
        } else if let Some(e) = &self.media.error {
            (theme::red(), format!("✖ {e}"))
        } else if let Some(m) = &self.media.data {
            (theme::green(), trf!("✔ {} files", "✔ {} Dateien", m.files))
        } else {
            (theme::yellow(), tr!("reading ...", "lese ...").into())
        };
        [src_status, tgt_status, exe_status, db_status, media_status, rom_status, vpmu_status, pup_status, studio_status]
    }

    /// The setup window: the paths of the source, the target and the programs. Every change works at once
    fn setup_window(&mut self, ctx: &egui::Context) {
        if !self.setup {
            return;
        }
        let [src, tgt, exe, db, media, rom, vpmu, pup, studio] = self.path_status();
        let mut open = true;
        // Escape first closes what lies above
        let covered = self.names_edit.is_some() || self.info.is_some() || self.check.is_some() || self.delete_ask.is_some() || !self.pending.is_empty() || egui::Popup::is_any_open(ctx);
        let screen = ctx.content_rect();
        egui::Window::new(RichText::new("Setup").strong().color(theme::cyan()))
            .id(Id::unique("setup"))
            .open(&mut open)
            .collapsible(false)
            .resizable([true, false])
            .default_width((screen.width() - 60.0).min(960.0))
            .min_width(600.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                ui.add_space(4.0);
                self.profile_row(ui);
                let rows: [(&str, &mut String, Kind, (Color32, String)); 9] = [
                    ("Source-Table-Folder:", &mut self.source, Kind::Folder, src),
                    ("Target-Table-Folder:", &mut self.target, Kind::Folder, tgt),
                    ("VPX Exe:", &mut self.vpx_exe, Kind::Exe, exe),
                    (tr!("Frontend database:", "Frontend-Datenbank:"), &mut self.popper_db, Kind::Database, db),
                    (tr!("Frontend media:", "Frontend-Medien:"), &mut self.media_path, Kind::Folder, media),
                    (tr!("PinMAME folder:", "PinMAME-Ordner:"), &mut self.pinmame_path, Kind::Folder, rom),
                    (tr!("VPMU ROMs:", "VPMU-ROMs:"), &mut self.vpmu_path, Kind::Folder, vpmu),
                    (tr!("PuP videos:", "PuP-Videos:"), &mut self.pup_path, Kind::Folder, pup),
                    (tr!("VPin Studio folder:", "VPin-Studio-Ordner:"), &mut self.studio_path, Kind::Folder, studio),
                ];
                let (label_w, button_w, status_w) = (185.0, 86.0, 170.0);
                for (label, value, kind, (color, status)) in rows {
                    ui.horizontal(|ui| {
                        let h = ui.spacing().interact_size.y;
                        ui.allocate_ui_with_layout(Vec2::new(label_w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(label_w);
                            ui.label(RichText::new(label).strong().color(theme::yellow()));
                        });
                        let gap = ui.spacing().item_spacing.x;
                        let width = (ui.available_width() - button_w - status_w - 2.0 * gap).max(150.0);
                        ui.add(egui::TextEdit::singleline(value).desired_width(width));
                        ui.allocate_ui_with_layout(Vec2::new(button_w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if theme::button(ui, true, tr!("Choose ...", "Wählen ...")) {
                                if let Some(p) = pick(kind, value) {
                                    *value = p;
                                }
                            }
                        });
                        let r = ui.allocate_ui_with_layout(Vec2::new(status_w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&status).color(color)).truncate());
                        });
                        if !status.is_empty() {
                            r.response.on_hover_text(status);
                        }
                    });
                }
                ui.separator();
                if theme::button(ui, true, tr!("Media names ...", "Medien-Namen ...")) && self.names_edit.is_none() {
                    self.names_edit = Some((self.names.clone(), true));
                }
                let tip = tr!("asks GitHub at the start for the number of the newest version; nothing is downloaded", "fragt beim Start auf GitHub nach der Nummer der neuesten Version; heruntergeladen wird nichts");
                if ui.checkbox(&mut self.ask_news, tr!("Tell me about new versions", "Auf neue Versionen hinweisen")).on_hover_text(tip).clicked() && self.newer.is_none() {
                    self.look_for_news();
                }
                ui.add_space(4.0);
            });
        if !open || (!covered && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.setup = false;
            self.profile_delete = false;
        }
    }

    /// The target folders of all profiles, each once
    fn all_targets(&self) -> Vec<PathBuf> {
        let mut out = vec![PathBuf::from(self.target.trim())];
        let others = self.profiles.list.iter().enumerate().filter(|(i, _)| *i != self.profiles.active).map(|(_, p)| PathBuf::from(p.settings.paths[1].trim()));
        for t in others {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out.retain(|t| !t.as_os_str().is_empty());
        out
    }

    /// The window with the names of the media types. They count once they are applied
    fn names_window(&mut self, ctx: &egui::Context) {
        let Some((mut names, mut rename)) = self.names_edit.take() else { return };
        let (mut open, mut apply, mut cancel) = (true, false, false);
        egui::Window::new(RichText::new(tr!("Names of the media types", "Namen der Medientypen")).strong().color(theme::orange()))
            .id(Id::unique("names"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(700.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(700.0);
                ui.label(RichText::new(tr!("Media are stored in the target as medias/(Type) name.ext. The names of the types are not fixed yet in VPX.", "Medien liegen im Ziel als medias/(Typ) Name.ext. Die Namen der Typen sind bei VPX noch nicht festgelegt.")).color(theme::gray()));
                ui.add_space(4.0);
                egui::Grid::new("names").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
                    for i in 0..MEDIA.len() {
                        ui.label(RichText::new(scan::media_label(i)).strong().color(theme::yellow()));
                        ui.add_sized([170.0, 22.0], egui::TextEdit::singleline(&mut names[i]));
                        let (color, text) = match media_names::problem(&names, i) {
                            Some((true, p)) => (theme::red(), format!("✖ {p}")),
                            Some((false, p)) => (theme::orange(), p),
                            None => {
                                let mut text = format!("medias/{}<Folder>.ext", media_names::prefix(&names[i]));
                                if !names[i].trim().eq_ignore_ascii_case(media_names::VPX[i]) {
                                    text += &trf!("     (VPX: {})", "     (VPX: {})", media_names::VPX[i]);
                                }
                                (theme::gray(), text)
                            }
                        };
                        ui.label(RichText::new(text).color(color));
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr!("Fill in:", "Eintragen:")).color(theme::text()));
                    if ui.add(egui::Button::new(tr!("Names of the VPX documentation", "Namen der VPX-Doku"))).on_hover_text(tr!("those that the frontend of VPX 10.9 uses at the moment", "die Namen, die das Frontend von VPX 10.9 zurzeit benutzt")).clicked() {
                        names = media_names::VPX.map(String::from);
                    }
                    if ui.add(egui::Button::new("Standard")).on_hover_text(tr!("the names this program starts with", "die Namen, mit denen dieses Programm anfängt")).clicked() {
                        names = media_names::standard();
                    }
                });
                ui.separator();
                let targets = self.all_targets().iter().map(|t| t.display().to_string()).collect::<Vec<_>>().join("\n");
                ui.checkbox(&mut rename, tr!("Also rename the media that are already in the target folders", "Auch die Medien umbenennen, die schon in den Zielordnern liegen")).on_hover_text(trf!("in the target folders of all profiles:\n{targets}", "in den Zielordnern aller Profile:\n{targets}"));
                if !rename {
                    ui.label(RichText::new(tr!("Media with the old names stay, and the tables are shown as having news.", "Medien mit den alten Namen bleiben liegen, und die Tische gelten als „Neues in der Quelle“.")).color(theme::orange()));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let idle = self.outstanding == 0 && self.pending.is_empty() && !self.renaming;
                    let valid = (0..MEDIA.len()).all(|i| media_names::problem(&names, i).is_none_or(|(bad, _)| !bad));
                    apply = theme::button(ui, idle && valid, tr!("Apply", "Übernehmen"));
                    cancel = theme::button(ui, true, tr!("Cancel", "Abbrechen"));
                    if !idle {
                        ui.label(RichText::new(tr!("waits until nothing is being copied", "wartet, bis nichts mehr kopiert wird")).color(theme::yellow()));
                    }
                });
            });
        if apply {
            let old = std::mem::replace(&mut self.names, names.map(|n| n.trim().to_string()));
            if old != self.names {
                self.updates_dirty = true;
                if rename {
                    self.rename_media(old);
                }
            }
        } else if open && !cancel && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.names_edit = Some((names, rename));
        }
    }

    /// Gives the media in the target folders their new names, in the background
    fn rename_media(&mut self, old: media_names::Names) {
        self.renaming = true;
        let (targets, new) = (self.all_targets(), self.names.clone());
        let (tx, ctx) = (self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Renamed(media_names::rename(&targets, &old, &new)));
            ctx.request_repaint();
        });
    }

    fn media_renamed(&mut self, r: media_names::Renamed) {
        self.renaming = false;
        self.updates_dirty = true;
        self.trees.borrow_mut().clear();
        self.msg(theme::green(), if r.files == 1 { tr!("✔ 1 media file renamed", "✔ 1 Mediendatei umbenannt").into() } else { trf!("✔ {} media files renamed", "✔ {} Mediendateien umbenannt", r.files) });
        for f in &r.taken {
            self.msg(theme::orange(), trf!("     not renamed, there is one with the new name: {}", "     nicht umbenannt, es gibt schon eine mit dem neuen Namen: {}", f.display()));
        }
        for e in &r.errors {
            self.msg(theme::red(), format!("✖ {e}"));
        }
    }

    /// The switches: which parts are migrated
    fn switches(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, theme::green(), |ui| {
            let o = &mut self.opts;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("Table files:", "Tischdateien:")).strong().color(theme::yellow()));
                ui.checkbox(&mut o.ini, ".ini");
                ui.checkbox(&mut o.info, ".info").on_hover_text(tr!("every table gets one: what the source file, the frontend and VPin Studio know of it", "jeder Tisch bekommt eine: was die Quelldatei, das Frontend und VPin Studio über ihn wissen"));
                ui.checkbox(&mut o.b2s, "Backglass (.directb2s)");
                ui.checkbox(&mut o.vbs, "Script (.vbs)");
                ui.checkbox(&mut o.other, tr!("other files of the same name", "weitere Dateien gleichen Namens"));
                ui.add_space(16.0);
                ui.label(RichText::new("PinMAME:").strong().color(theme::yellow()));
                ui.checkbox(&mut o.rom, "ROM");
                ui.checkbox(&mut o.nvram, tr!("NVRAM (high scores)", "NVRAM (Highscores)"));
                ui.checkbox(&mut o.altsound, "AltSound");
                ui.checkbox(&mut o.altcolor, "AltColor");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("Media:", "Medien:")).strong().color(theme::yellow()));
                for i in 0..MEDIA.len() {
                    ui.checkbox(&mut o.media[i], scan::media_label(i));
                }
                ui.add_space(16.0);
                ui.label(RichText::new("PuP:").strong().color(theme::yellow()));
                ui.checkbox(&mut o.pup, tr!("PuP pack", "PuP-Pack"));
                ui.add_space(16.0);
                ui.label(RichText::new("DMD:").strong().color(theme::yellow()));
                ui.checkbox(&mut o.flex, "FlexDMD / UltraDMD");
                ui.add_space(16.0);
                ui.label(RichText::new(tr!("Music:", "Musik:")).strong().color(theme::yellow()));
                ui.checkbox(&mut o.music, "PlayMusic");
            });
        });
    }

    fn source_list(&mut self, ui: &mut egui::Ui) {
        let dragging: Vec<usize> = egui::DragAndDrop::payload::<DragTables>(ui.ctx()).map(|d| d.0.clone()).unwrap_or_default();
        // what happened in the list, done after it is drawn
        let mut update: Option<usize> = None;
        let mut clicked: Option<(usize, egui::Modifiers)> = None;
        let mut drag_start: Option<(usize, bool)> = None; // (table, vertical)
        let mut action: Option<&str> = None;
        let mut under_pointer: Option<usize> = None; // position in 'shown' while drawing a selection
        let mut shown: Vec<usize> = Vec::new();
        theme::card(ui, theme::pink(), |ui| {
            ui.horizontal(|ui| {
                theme::heading(ui, tr!("Source tables", "Quell-Tische"), theme::pink());
                ui.label(RichText::new(format!("{}", self.sources.len())).color(theme::gray()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let refresh = theme::button(ui, Path::new(self.source.trim()).is_dir(), "↻");
                    if refresh {
                        // the tables, and what belongs to them: media and ROMs
                        self.scan_source();
                        if !self.media_path.trim().is_empty() {
                            self.scan_media();
                        }
                        self.scan_pinmame();
                        if !self.vpmu_path.trim().is_empty() {
                            self.scan_vpmu();
                        }
                    }
                    // narrower in a small window, so that the tick box beside it keeps its place
                    let width = (ui.available_width() - 110.0).clamp(60.0, 180.0);
                    ui.add(egui::TextEdit::singleline(&mut self.filter_src).hint_text("Filter ...").desired_width(width));
                    let tip = tr!("show only the tables marked light green: migrated, but updated in the source or not complete", "nur die hellgrün markierten Tische zeigen: migriert, aber in der Quelle aktualisiert oder nicht vollständig");
                    ui.checkbox(&mut self.only_news, RichText::new(tr!("only news", "nur Neues")).color(theme::light_green())).on_hover_text(tip);
                });
            });
            // the order of the tables, and what to do with the selection: always there (greyed out when there is
            // nothing to do), so that the list does not move
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("Sort:", "Sortieren:")).color(theme::text()));
                egui::ComboBox::from_id_salt("sort").width(92.0).selected_text(self.sort.name()).show_ui(ui, |ui| {
                    for s in Sort::ALL {
                        ui.selectable_value(&mut self.sort, s, s.name());
                    }
                }).response.on_hover_text(tr!("sort the tables by ... (maker and year from the name of the table)", "die Tische sortieren nach ... (Hersteller und Jahr aus dem Namen des Tisches)"));
                let arrow = if self.sort_down { "↓" } else { "↑" };
                if ui.add(egui::Button::new(RichText::new(arrow).color(Color32::BLACK)).fill(theme::button_color())).on_hover_text(if self.sort_down { tr!("descending", "absteigend") } else { tr!("ascending", "aufsteigend") }).clicked() {
                    self.sort_down = !self.sort_down;
                }
                let news = self.selected.iter().filter(|&&i| self.sources.get(i).is_some_and(|t| self.has_news(t))).count();
                if theme::button(ui, news > 0, &trf!("Migrate news ({news})", "Neues migrieren ({news})")) {
                    action = Some("news");
                }
                let selected = self.selected.len();
                let r = ui.add_enabled(selected > 0, egui::Button::new(RichText::new(trf!("Clear ({selected})", "Aufheben ({selected})")).color(Color32::BLACK)).fill(theme::button_color()));
                if r.on_hover_text(tr!("clears the selection", "hebt die Auswahl auf")).clicked() {
                    action = Some("clear");
                }
                let ready = !self.sources.is_empty() && self.target_data.is_some() && !self.reading();
                let r = ui.add_enabled(ready, egui::Button::new(RichText::new(tr!("Group ...", "Gruppieren ...")).color(Color32::BLACK)).fill(theme::button_color()));
                if r.on_hover_text(tr!("finds the tables that belong together, to migrate each group into one folder", "findet zusammengehörende Tische, um jede Gruppe in einen Folder zu migrieren")).clicked() {
                    action = Some("group");
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let hint = |ui: &mut egui::Ui, text: &str, color: Color32| ui.label(RichText::new(text).size(11.0).color(color));
                hint(ui, tr!("Drag sideways onto a folder · drag up or down, Ctrl or Shift click: select ·", "Waagrecht auf einen Folder ziehen · senkrecht aufziehen, Strg- oder Shift-Klick: auswählen ·"), theme::gray());
                hint(ui, tr!("✔ migrated", "✔ migriert"), theme::green());
                hint(ui, tr!("· light green: news in the source", "· hellgrün: Neues in der Quelle"), theme::light_green());
            });
            let filter = self.filter_src.trim().to_lowercase();
            shown = (0..self.sources.len())
                .filter(|&i| {
                    let t = &self.sources[i];
                    if self.only_news && !self.has_news(t) {
                        return false;
                    }
                    if filter.is_empty() {
                        return true;
                    }
                    let p = self.popper.get(&t.stem.to_lowercase());
                    t.stem.to_lowercase().contains(&filter) || p.is_some_and(|p| p.display.to_lowercase().contains(&filter) || p.rom.to_lowercase().contains(&filter))
                })
                .collect();
            match self.sort {
                Sort::Name if self.sort_down => shown.reverse(),
                Sort::Name => {}
                Sort::Size => sort_by(&mut shown, self.sort_down, |i| Some(self.sources[i].size)),
                Sort::Year => sort_by(&mut shown, self.sort_down, |i| self.maker_year(&self.sources[i]).map(|(_, y)| y)),
                Sort::Maker => sort_by(&mut shown, self.sort_down, |i| self.maker_year(&self.sources[i]).map(|(m, _)| m.to_lowercase()).filter(|m| !m.is_empty())),
            }
            if self.only_news && shown.is_empty() && !self.sources.is_empty() {
                ui.label(RichText::new(tr!("no tables with news", "keine Tische mit Neuem")).color(theme::gray()));
            }
            let row_h = 22.0;
            let pointer = ui.input(|i| i.pointer.latest_pos());
            egui::ScrollArea::vertical().id_salt("sources").auto_shrink([false, false]).show_rows(ui, row_h, shown.len(), |ui, range| {
                let first = range.start;
                let mut last_rect = None;
                for (pos, &i) in shown[range.clone()].iter().enumerate().map(|(k, i)| (k + first, i)) {
                    let t = &self.sources[i];
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
                    let resp = ui.interact(rect, Id::unique(("src", i)), Sense::click_and_drag());
                    if resp.drag_started() {
                        let (origin, now) = ui.input(|inp| (inp.pointer.press_origin(), inp.pointer.interact_pos()));
                        let d = match (origin, now) {
                            (Some(o), Some(n)) => n - o,
                            _ => Vec2::ZERO,
                        };
                        let vertical = d.y.abs() > d.x.abs() * 1.2;
                        if !vertical {
                            // the selection is dragged if the table is in it, else the table alone
                            let tables = if self.selected.contains(&i) { self.selected.iter().copied().collect() } else { vec![i] };
                            egui::DragAndDrop::set_payload(ui.ctx(), DragTables(tables));
                        }
                        drag_start = Some((i, vertical));
                    }
                    if resp.clicked() {
                        // the keys held when the button went up (Ctrl may be released already in this frame)
                        let mods = ui.input(|inp| {
                            inp.events
                                .iter()
                                .rev()
                                .find_map(|e| match e {
                                    egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, modifiers, .. } => Some(*modifiers),
                                    _ => None,
                                })
                                .unwrap_or(inp.modifiers)
                        });
                        clicked = Some((i, mods));
                    }
                    if let Some(p) = pointer {
                        if p.y >= rect.top() {
                            under_pointer = Some(pos);
                        }
                        if pos == first && p.y < rect.top() {
                            under_pointer = Some(pos);
                        }
                    }
                    last_rect = Some(rect);
                    let placement = self.placement(t);
                    let done = placement.is_some();
                    let news = self.updates.get(&t.stem.to_lowercase()).filter(|_| done);
                    let game = self.popper.get(&t.stem.to_lowercase());
                    let painter = ui.painter_at(rect);
                    let selected = self.selected.contains(&i);
                    if dragging.contains(&i) {
                        painter.rect_filled(rect, 5.0, theme::pink().gamma_multiply(0.3));
                    } else if selected {
                        painter.rect(rect, 5.0, theme::pink().gamma_multiply(0.2), egui::Stroke::new(1.0, theme::pink().gamma_multiply(0.7)), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 5.0, theme::row());
                    }
                    let font = egui::FontId::proportional(14.0);
                    let small = egui::FontId::proportional(12.0);
                    let y = rect.center().y;
                    let (mark, mark_color) = match (done, news) {
                        (true, Some(_)) => ("•", theme::light_green()),
                        (true, None) => ("✔", theme::green()),
                        _ => ("•", theme::gray()),
                    };
                    painter.text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, mark, font.clone(), mark_color);
                    // right side: size, the other files, the ROM
                    let mut x = rect.right() - 6.0;
                    let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, size(t.size), small.clone(), theme::gray());
                    x = r.left() - 12.0;
                    // the plan for the folder it is in, else for a folder of its own
                    let (folder, main) = match &placement {
                        Some((f, main)) => (f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), *main),
                        None => (scan::folder_name(&t.stem), true),
                    };
                    let plan = self.plan_for(t, &folder, main);
                    let media_n = plan.count(plan::Kind::Media);
                    if media_n > 0 {
                        let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, trf!("{media_n} media", "{media_n} Medien"), small.clone(), theme::orange());
                        x = r.left() - 12.0;
                    }
                    let comp = t.companion_text();
                    if !comp.is_empty() {
                        let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, comp, small.clone(), theme::teal());
                        x = r.left() - 12.0;
                    }
                    for (kind, tag, tag_color) in [(plan::Kind::Music, "♪", theme::orange()), (plan::Kind::MusicFile, "♪", theme::orange()), (plan::Kind::Flex, "Flex", theme::green()), (plan::Kind::Pup, "PuP", theme::pink()), (plan::Kind::AltColor, "AC", theme::yellow()), (plan::Kind::AltSound, "AS", theme::yellow())] {
                        if plan.has(kind) {
                            let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, tag, small.clone(), tag_color);
                            x = r.left() - 8.0;
                        }
                    }
                    let script_rom = self.scripts.get(&t.stem.to_lowercase()).and_then(|s| s.rom.as_deref());
                    let pm = self.pinmame.data.as_ref();
                    let big = plan::vpmu_rom(game, self.scripts.get(&t.stem.to_lowercase()), pm, self.vpmu.data.as_ref()).map(|(name, _)| name);
                    if let Some(rom) = big.as_deref().or_else(|| game.map(|g| g.rom.as_str())).filter(|r| !r.is_empty()).or(script_rom) {
                        let found = big.is_some() || pm.is_none_or(|pm| pm.rom_found(rom).is_some());
                        // an alias shows the ROM PinMAME runs for it
                        let shown = match pm.map(|pm| pm.resolve(rom)).filter(|r| !r.eq_ignore_ascii_case(rom)) {
                            Some(real) => format!("{rom} → {real}"),
                            None => rom.to_string(),
                        };
                        let r = painter.text(egui::pos2(x - 4.0, y), egui::Align2::RIGHT_CENTER, shown, small.clone(), if found { theme::cyan() } else { theme::red() });
                        x = r.left() - 12.0;
                    }
                    let clip = egui::Rect::from_min_max(rect.min, egui::pos2(x.max(rect.left() + 40.0), rect.max.y));
                    let color = match (done, news) {
                        (true, Some(_)) => theme::light_green(),
                        (true, None) => theme::green(),
                        _ => theme::strong(),
                    };
                    ui.painter_at(clip).text(egui::pos2(rect.left() + 24.0, y), egui::Align2::LEFT_CENTER, &t.stem, font, color);
                    if news.is_some() && resp.double_clicked() {
                        update = Some(i);
                    }
                    if !dragging.is_empty() || self.rubber.is_some() {
                        continue;
                    }
                    resp.on_hover_ui(|ui| {
                        // beside the name the wheel, if there is one
                        let wheel = plan::wheel(t, game, self.media.data.as_ref()).and_then(|p| self.wheel_texture(ui.ctx(), &p));
                        ui.horizontal(|ui| {
                            if let Some(tex) = &wheel {
                                let size = tex.resolution_vec2();
                                ui.image((tex.id(), size * (80.0 / size.x.max(size.y).max(1.0))));
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&t.stem).strong().color(theme::strong()));
                                match game {
                                    Some(g) => {
                                        ui.label(RichText::new(format!("Frontend: {}", g.display)).color(theme::cyan()));
                                        if !g.rom.is_empty() {
                                            ui.label(RichText::new(format!("ROM: {}", g.rom)).color(theme::cyan()));
                                        }
                                    }
                                    None if !self.popper.is_empty() => {
                                        ui.label(RichText::new(tr!("not in the frontend database", "nicht in der Frontend-Datenbank")).color(theme::orange()));
                                    }
                                    None => {}
                                }
                            });
                        });
                        if let Some(news) = news {
                            news_lines(ui, tr!("New in the source since the migration:", "Neu in der Quelle seit der Migration:"), news);
                            ui.label(RichText::new(tr!("Double click: migrate the news", "Doppelklick: das Neue migrieren")).strong().color(theme::light_green()));
                        }
                        match &placement {
                            Some(_) => {
                                let role = if main { tr!("main table", "Haupttisch") } else { tr!("side table", "Nebentisch") };
                                ui.label(RichText::new(trf!("Migrated to \"{folder}\" ({role}):", "Migriert nach „{folder}“ ({role}):")).color(theme::gray()));
                            }
                            None => {
                                ui.label(RichText::new(trf!("Is copied to \"{folder}\":", "Wird kopiert nach „{folder}“:")).color(theme::gray()));
                            }
                        }
                        for (kind, item) in &plan.items {
                            let color = match kind {
                                plan::Kind::Table => theme::strong(),
                                plan::Kind::Side => theme::teal(),
                                plan::Kind::Rom => theme::cyan(),
                                plan::Kind::Media => theme::orange(),
                                plan::Kind::AltSound | plan::Kind::AltColor => theme::yellow(),
                                plan::Kind::Pup => theme::pink(),
                                plan::Kind::Flex => theme::green(),
                                plan::Kind::Music | plan::Kind::MusicFile => theme::orange(),
                            };
                            let folder_mark = if kind.is_folder() { trf!("{}  (folder)", "{}  (Ordner)", std::path::MAIN_SEPARATOR) } else { String::new() };
                            ui.label(RichText::new(format!("  {}{folder_mark}", item.rel.display())).color(color));
                        }
                        if let Some(i) = &plan.info {
                            ui.label(RichText::new(trf!("  {}  (from: {})", "  {}  (aus: {})", i.rel.display(), i.origin())).color(theme::teal()));
                        }
                        for (a, rom) in &plan.aliases {
                            ui.label(RichText::new(format!("  {}  ({a} → {rom})", alias::rel().display())).color(theme::cyan()));
                        }
                        for m in &plan.missing {
                            ui.label(RichText::new(format!("  ✖ {m}")).color(theme::red()));
                        }
                    });
                }
                // drawing a selection: scroll along when the mouse leaves the list
                if self.rubber.is_some() {
                    if let (Some(p), Some(last)) = (pointer, last_rect) {
                        let clip = ui.clip_rect();
                        if p.y < clip.top() {
                            ui.scroll_with_delta(Vec2::new(0.0, 10.0));
                        } else if p.y > clip.bottom() {
                            ui.scroll_with_delta(Vec2::new(0.0, -10.0));
                        }
                        if p.y > last.bottom() {
                            under_pointer = Some(range.end.saturating_sub(1));
                        }
                        ui.ctx().request_repaint();
                    }
                }
            });
        });

        // ---- what happened ----
        let pos_of = |i: usize| shown.iter().position(|&s| s == i);
        if let Some((i, vertical)) = drag_start {
            if vertical {
                let ctrl = ui.input(|inp| inp.modifiers.command);
                let base = if ctrl { self.selected.clone() } else { BTreeSet::new() };
                self.rubber = Some(Rubber { start: i, base });
            } else if !self.selected.contains(&i) {
                self.selected = BTreeSet::from([i]);
                self.anchor = Some(i);
            }
        }
        if let Some(r) = &self.rubber {
            if !ui.input(|inp| inp.pointer.primary_down()) {
                self.anchor = Some(r.start);
                self.rubber = None;
            } else if let (Some(a), Some(b)) = (pos_of(r.start), under_pointer) {
                let mut sel = r.base.clone();
                sel.extend(shown[a.min(b)..=a.max(b).min(shown.len() - 1)].iter().copied());
                self.selected = sel;
            }
        }
        if let Some((i, m)) = clicked {
            if m.shift {
                if let (Some(a), Some(b)) = (self.anchor.and_then(pos_of), pos_of(i)) {
                    if !m.command {
                        self.selected.clear();
                    }
                    self.selected.extend(shown[a.min(b)..=a.max(b)].iter().copied());
                }
            } else if m.command {
                if !self.selected.remove(&i) {
                    self.selected.insert(i);
                }
                self.anchor = Some(i);
            } else {
                self.selected = BTreeSet::from([i]);
                self.anchor = Some(i);
            }
        }
        // keys: Strg+A selects all shown tables, Esc none
        if ui.memory(|m| m.focused().is_none()) && self.pending.is_empty() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                self.selected = shown.iter().copied().collect();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.selected.clear();
            }
        }
        let selection: Vec<usize> = self.selected.iter().copied().collect();
        match action {
            Some("news") => {
                for i in selection {
                    if self.sources.get(i).is_some_and(|t| self.updates.contains_key(&t.stem.to_lowercase())) {
                        self.migrate_news(i);
                    }
                }
            }
            Some("clear") => self.selected.clear(),
            Some("group") => self.start_grouping(),
            _ => {}
        }
        if let Some(i) = update {
            self.migrate_news(i);
        }
    }

    /// Copies what is new in the source of a migrated table into its folder: files missing there,
    /// and files that are newer or of another size in the source (these are replaced)
    fn migrate_news(&mut self, index: usize) {
        let Some(t) = self.sources.get(index) else { return };
        let Some((folder, main)) = self.placement(t) else { return };
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let plan = self.plan_for(t, &name, main);
        let source_vpx = t.vpx.clone();
        let files: Vec<(PathBuf, PathBuf)> = plan.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
        let abs: Vec<(PathBuf, PathBuf)> = files.iter().map(|(s, r)| (s.clone(), folder.join(r))).collect();
        let changed = plan::changed(&abs);
        let aliases = alias::missing(&folder, &plan.aliases);
        let mut texts = plan::describe(&abs, &changed);
        texts.extend(alias::describe(&aliases));
        texts.extend(plan.info.as_ref().and_then(|i| i.news(&folder)));
        let table = t.stem.clone();
        if texts.is_empty() {
            self.msg(theme::gray(), trf!("{table}: nothing new in the source", "{table}: nichts Neues in der Quelle"));
            self.updates_dirty = true;
            return;
        }
        // only the changed files, also of folders (a PuP pack is not copied again as a whole)
        let files = changed.iter().filter_map(|c| c.dst.strip_prefix(&folder).ok().map(|rel| (c.src.clone(), rel.to_path_buf()))).collect();
        self.msg(theme::light_green(), trf!("Updating {table}:", "Aktualisiere {table}:"));
        for text in &texts {
            self.msg(theme::light_green(), format!("     {text}"));
        }
        // the folder it is in and its role there are noted, so that later updates use them too
        self.links.set(&source_vpx, Link { folder: folder.clone(), main });
        self.send_job(copy::Job { table, dest: folder, files, aliases, info: plan.info, overwrite: true });
    }

    fn target_list(&mut self, ui: &mut egui::Ui) {
        let dragging: Option<Vec<usize>> = egui::DragAndDrop::payload::<DragTables>(ui.ctx()).map(|d| d.0.clone());
        let target_ok = Path::new(self.target.trim()).is_dir();
        let mut drop: Option<(Vec<usize>, Option<PathBuf>)> = None;
        let (mut toggle, mut launch, mut select): (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) = (None, None, None);
        let (mut ask_delete, mut show_info): (Option<PathBuf>, Option<PathBuf>) = (None, None);
        // no deleting while tables are copied (or wait for an answer)
        let can_delete = self.outstanding == 0 && self.pending.is_empty() && self.deleting.is_none();
        theme::card(ui, theme::orange(), |ui| {
            ui.horizontal(|ui| {
                theme::heading(ui, tr!("Target folders", "Ziel-Folder"), theme::orange());
                let n = self.target_data.as_ref().map_or(0, |t| t.folders.len());
                ui.label(RichText::new(format!("{n}")).color(theme::gray()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, target_ok, "↻") {
                        self.scan_target();
                    }
                    let ready = target_ok && n > 0 && !self.target_scanning && !self.scripts_busy;
                    let r = ui.add_enabled(ready, egui::Button::new(RichText::new(tr!("Check", "Prüfen")).color(Color32::BLACK)).fill(theme::button_color()));
                    if r.on_hover_text(tr!("looks for folders without a table, tables without their ROM and files left behind; changes nothing", "sucht Folder ohne Tisch, Tische ohne ihre ROM und übrig gebliebene Dateien; ändert nichts")).clicked() {
                        self.start_check();
                    }
                    let width = ui.available_width().clamp(60.0, 180.0);
                    ui.add(egui::TextEdit::singleline(&mut self.filter_tgt).hint_text("Filter ...").desired_width(width));
                });
            });

            // the drop zone for a new folder
            let selected = self.selected.len();
            let can_click = target_ok && selected > 0 && dragging.is_none();
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), if can_click { Sense::click() } else { Sense::hover() });
            let resp = if can_click { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
            let hover = target_ok && resp.dnd_hover_payload::<DragTables>().is_some();
            let painter = ui.painter();
            let (fill, stroke) = if hover {
                (theme::pink().gamma_multiply(0.35), egui::Stroke::new(2.0, theme::pink()))
            } else if dragging.is_some() && target_ok {
                (theme::row(), egui::Stroke::new(2.0, theme::button_color()))
            } else if can_click && resp.hovered() {
                (theme::row(), egui::Stroke::new(1.0, theme::button_color()))
            } else {
                (theme::field(), egui::Stroke::new(1.0, theme::button_color().gamma_multiply(0.6)))
            };
            painter.rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
            painter.text(rect.center() - Vec2::new(0.0, 9.0), egui::Align2::CENTER_CENTER, tr!("+  New folder", "+  Neuer Folder"), egui::FontId::proportional(18.0), if target_ok { theme::button_color() } else { theme::gray() });
            let one = dragging.as_ref().filter(|d| d.len() == 1).and_then(|d| self.sources.get(d[0]));
            let many = dragging.as_ref().map_or(0, |d| d.len());
            let sub = match (target_ok, one) {
                (false, _) => tr!("first choose a Target-Table-Folder", "zuerst einen Target-Table-Folder wählen").to_string(),
                (true, None) if hover && many > 1 => trf!("{many} tables – each gets a folder of its own", "{many} Tische – jeder bekommt einen eigenen Folder"),
                (true, Some(t)) if hover => {
                    let name = scan::folder_name(&t.stem);
                    if Path::new(self.target.trim()).join(&name).exists() {
                        trf!("\"{name}\" exists already – the table is copied into it", "„{name}“ gibt es schon – der Tisch wird hineinkopiert")
                    } else {
                        trf!("creates \"{name}\"", "erzeugt „{name}“")
                    }
                }
                (true, _) if selected == 1 => tr!("drag a source table here, or click: the selected table", "Quell-Tisch hierher ziehen oder klicken: der ausgewählte Tisch").to_string(),
                (true, _) if selected > 1 => trf!("drag source tables here, or click: the {selected} selected tables", "Quell-Tische hierher ziehen oder klicken: die {selected} ausgewählten Tische"),
                (true, _) => tr!("drag a source table here", "Quell-Tisch hierher ziehen").to_string(),
            };
            painter.text(rect.center() + Vec2::new(0.0, 12.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(12.0), theme::gray());
            if can_click && resp.clicked() {
                drop = Some((self.selected.iter().copied().collect(), None));
            }
            if target_ok {
                if let Some(d) = resp.dnd_release_payload::<DragTables>() {
                    drop = Some((d.0.clone(), None));
                }
            }
            ui.add_space(4.0);

            let Some(target) = &self.target_data else {
                if self.target_scanning {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(tr!("reading target folders ...", "lese Ziel-Folder ...")).color(theme::yellow()));
                    });
                }
                return;
            };
            let filter = self.filter_tgt.trim().to_lowercase();
            // the folders, and below an opened folder its tables
            let mut rows: Vec<(usize, Option<usize>)> = Vec::new();
            for (fi, f) in target.folders.iter().enumerate() {
                if filter.is_empty() || f.name.to_lowercase().contains(&filter) || f.tables.iter().any(|t| t.to_lowercase().contains(&filter)) {
                    rows.push((fi, None));
                    if self.expanded.contains(&f.path) {
                        rows.extend((0..f.tables.len()).map(|ti| (fi, Some(ti))));
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let hint = |ui: &mut egui::Ui, text: &str, color: Color32| ui.label(RichText::new(text).size(11.0).color(color));
                hint(ui, tr!("green: complete", "grün: vollständig"), theme::green());
                hint(ui, tr!("· light green: news in the source", "· hellgrün: Neues in der Quelle"), theme::light_green());
                hint(ui, tr!("· not colored: not from this source folder", "· ohne Farbe: nicht aus diesem Quellordner"), theme::gray());
            });
            let sources: HashMap<String, &SourceTable> = self.sources.iter().map(|t| (links::vpx_name(&t.vpx), t)).collect();
            let row_h = 22.0;
            egui::ScrollArea::vertical().id_salt("targets").auto_shrink([false, false]).show_rows(ui, row_h, rows.len(), |ui, range| {
                for &(fi, ti) in &rows[range] {
                    let f = &target.folders[fi];
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                    let hover = resp.dnd_hover_payload::<DragTables>().is_some();
                    let painter = ui.painter_at(rect);
                    let chosen = ti.is_none() && self.sel_folder.as_ref() == Some(&f.path);
                    if hover {
                        painter.rect(rect, 5.0, theme::pink().gamma_multiply(0.35), egui::Stroke::new(1.5, theme::pink()), egui::StrokeKind::Inside);
                    } else if chosen {
                        painter.rect(rect, 5.0, theme::orange().gamma_multiply(0.25), egui::Stroke::new(1.0, theme::orange()), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 5.0, theme::row());
                    }
                    let y = rect.center().y;
                    let font = egui::FontId::proportional(14.0);
                    let small = egui::FontId::proportional(12.0);
                    // a dropped table goes into the folder, also when dropped on one of its tables
                    if let Some(d) = resp.dnd_release_payload::<DragTables>() {
                        drop = Some((d.0.clone(), Some(f.path.clone())));
                    }
                    match ti {
                        None => {
                            let news: Vec<Option<&[String]>> = f.tables.iter().map(|t| self.table_news(&sources, &f.path, t)).collect();
                            let color = state_color(folder_state(&news));
                            let (count, count_color) = match f.tables.len() {
                                0 => (tr!("empty", "leer").to_string(), theme::orange()),
                                1 => ("1 VPX".to_string(), theme::gray()),
                                n => (format!("{n} VPX"), theme::yellow()),
                            };
                            let r = painter.text(egui::pos2(rect.right() - 6.0, y), egui::Align2::RIGHT_CENTER, count, small, count_color);
                            let open = self.expanded.contains(&f.path);
                            let arrow = if f.tables.is_empty() { "▹" } else if open { "▾" } else { "▸" };
                            painter.text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, arrow, font.clone(), theme::orange());
                            let clip = egui::Rect::from_min_max(rect.min, egui::pos2(r.left() - 10.0, rect.max.y));
                            ui.painter_at(clip).text(egui::pos2(rect.left() + 22.0, y), egui::Align2::LEFT_CENTER, &f.name, font, color);
                            // the arrow opens the folder, the name selects it
                            let on_arrow = resp.interact_pointer_pos().is_some_and(|p| p.x < rect.left() + 20.0);
                            if !f.tables.is_empty() && (resp.double_clicked() || (resp.clicked() && on_arrow)) {
                                toggle = Some(f.path.clone());
                            } else if resp.clicked() {
                                select = Some(f.path.clone());
                            }
                            resp.context_menu(|ui| {
                                // the default action: first, bold, and Enter runs it
                                let info = ui.button(RichText::new(tr!("ℹ  Info ...", "ℹ  Info ...")).strong().color(theme::strong()));
                                if ui.memory(|m| m.focused().is_none()) {
                                    info.request_focus();
                                }
                                if info.clicked() {
                                    show_info = Some(f.path.clone());
                                    ui.close();
                                }
                                ui.separator();
                                let tip = if can_delete { tr!("moves the folder with all its files to the recycle bin", "verschiebt den Folder mit allen Dateien in den Papierkorb") } else { tr!("not while copying or deleting", "nicht während kopiert oder gelöscht wird") };
                                if ui.add_enabled(can_delete, egui::Button::new(RichText::new(tr!("🗑  Delete folder ...", "🗑  Folder löschen ...")).color(theme::red()))).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                                    ask_delete = Some(f.path.clone());
                                    ui.close();
                                }
                            });
                            if dragging.is_none() {
                                resp.on_hover_ui(|ui| {
                                    self.folder_flyover(ui, &f.path);
                                    for (table, news) in f.tables.iter().zip(&news) {
                                        match news {
                                            Some([]) => {}
                                            Some(news) => news_lines(ui, &trf!("New in the source for {table}:", "Neu in der Quelle für {table}:"), news),
                                            None => {
                                                ui.label(RichText::new(trf!("not from this source folder: {table}", "nicht aus diesem Quellordner: {table}")).color(theme::gray()));
                                            }
                                        }
                                    }
                                });
                            }
                        }
                        Some(ti) => {
                            let table = &f.tables[ti];
                            let news = self.table_news(&sources, &f.path, table);
                            let color = state_color(folder_state(&[news]));
                            painter.text(egui::pos2(rect.left() + 26.0, y), egui::Align2::LEFT_CENTER, "▸", font.clone(), color);
                            let mut right = rect.right() - 6.0;
                            if f.tables.len() > 1 && self.is_main(&f.path, &table.to_lowercase()) {
                                let r = painter.text(egui::pos2(right, y), egui::Align2::RIGHT_CENTER, tr!("main table", "Haupttisch"), small.clone(), theme::yellow());
                                right = r.left() - 8.0;
                            }
                            let clip = egui::Rect::from_min_max(rect.min, egui::pos2(right, rect.max.y));
                            ui.painter_at(clip).text(egui::pos2(rect.left() + 44.0, y), egui::Align2::LEFT_CENTER, table, font, color);
                            if resp.double_clicked() {
                                launch = Some(f.path.join(table));
                            }
                            if dragging.is_none() {
                                resp.on_hover_ui(|ui| {
                                    ui.label(tr!("Double click: start with VPX", "Doppelklick: mit VPX starten"));
                                    if let Some(news) = news.filter(|n| !n.is_empty()) {
                                        news_lines(ui, tr!("New in the source since the migration:", "Neu in der Quelle seit der Migration:"), news);
                                    }
                                });
                            }
                        }
                    }
                }
            });
        });
        if let Some(p) = toggle {
            if !self.expanded.remove(&p) {
                self.expanded.insert(p);
            }
        }
        if let Some(t) = launch {
            self.launch(&t);
        }
        if show_info.is_some() {
            self.info = show_info;
        }
        if ask_delete.is_some() {
            self.delete_ask = ask_delete;
        }
        if let Some(f) = select {
            self.sel_folder = if self.sel_folder.as_ref() == Some(&f) { None } else { Some(f) };
        }
        match drop {
            Some((tables, None)) => self.drop_on_new(tables),
            Some((tables, Some(dest))) => self.request_batch(tables, dest),
            None => {}
        }
    }

    /// Whether something of the source or the target is still being read
    fn reading(&self) -> bool {
        self.source_scanning || self.target_scanning || self.media.busy || self.pinmame.busy || self.vpmu.busy || self.pup.busy || self.studio.busy || self.scripts_busy || self.renaming
    }

    /// The maker and the year of a table: from its file name, else from the frontend
    fn maker_year(&self, t: &SourceTable) -> Option<(String, u16)> {
        scan::maker_year(&t.stem).or_else(|| self.popper.get(&t.stem.to_lowercase()).and_then(|g| scan::maker_year(&g.display).or_else(|| scan::maker_year(&g.name))))
    }

    // ---------- the report on the source and the check of the target ----------

    /// All source tables with their parts. What is missing depends on the switches, as in the tooltips
    fn report(&self) -> report::Report {
        use report::Cell;
        let mut head: Vec<String> = [tr!("Table", "Tisch"), tr!("Maker", "Hersteller"), tr!("Year", "Jahr"), "Status", "Folder", "ROM", "Backglass"].map(String::from).to_vec();
        head.extend((0..MEDIA.len()).map(|i| scan::media_label(i).to_string()));
        head.extend(["AltSound", "AltColor", tr!("PuP pack", "PuP-Pack"), tr!("Size", "Größe"), tr!("Missing", "Fehlt")].map(String::from));
        let all = plan::Options { altsound: true, altcolor: true, pup: true, media: [true; MEDIA.len()], ..Default::default() };
        let (mut migrated, mut news, mut lacking, mut bytes) = (0, 0, 0, 0);
        let mut rows = Vec::new();
        for t in &self.sources {
            let key = t.stem.to_lowercase();
            let placement = self.placement(t);
            let (folder, main) = match &placement {
                Some((f, main)) => (f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), *main),
                None => (scan::folder_name(&t.stem), true),
            };
            let status = match (placement.is_some(), self.has_news(t)) {
                (true, true) => tr!("migrated, news in the source", "migriert, Neues in der Quelle"),
                (true, false) => tr!("migrated", "migriert"),
                _ => tr!("not migrated", "nicht migriert"),
            };
            migrated += placement.is_some() as usize;
            news += self.has_news(t) as usize;
            bytes += t.size;
            let sources = plan::Sources { game: self.popper.get(&key), script: self.scripts.get(&key), media: self.media.data.as_ref(), pinmame: self.pinmame.data.as_ref(), pup: self.pup.data.as_ref(), vpmu: self.vpmu.data.as_ref(), studio: self.studio.data.as_ref(), names: Some(&self.names) };
            let full = plan::plan(t, &folder, main, sources, &all);
            let missing = plan::plan(t, &folder, main, sources, &self.opts).missing.join(", ");
            lacking += !missing.is_empty() as usize;
            let big = plan::vpmu_rom(sources.game, sources.script, sources.pinmame, sources.vpmu).map(|(name, _)| name);
            let rom = big.as_deref().or(sources.game.map(|g| g.rom.as_str())).filter(|r| !r.is_empty()).or(sources.script.and_then(|s| s.rom.as_deref())).unwrap_or_default();
            let (maker, year) = self.maker_year(t).map(|(m, y)| (m, y.to_string())).unwrap_or_default();
            let there = |start: String| full.items.iter().any(|(k, i)| *k == plan::Kind::Media && i.rel.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&start)));
            let mut row = vec![Cell::Text(t.stem.clone()), Cell::Text(maker), Cell::Text(year), Cell::Text(status.into()), Cell::Text(if placement.is_some() { folder.clone() } else { String::new() }), Cell::Text(rom.into())];
            row.push(Cell::There(t.companions.iter().any(|c| c.extension().is_some_and(|e| e.eq_ignore_ascii_case("directb2s")))));
            row.extend(self.names.iter().map(|n| Cell::There(there(media_names::prefix(n)))));
            row.extend([plan::Kind::AltSound, plan::Kind::AltColor, plan::Kind::Pup].map(|k| Cell::There(full.has(k))));
            row.push(Cell::Number(t.size, size(t.size)));
            row.push(Cell::Missing(missing));
            rows.push(row);
        }
        let n = |n: usize| n.to_string();
        let summary = vec![
            (tr!("Tables", "Tische").to_string(), n(rows.len())),
            (tr!("Migrated", "Migriert").to_string(), n(migrated)),
            (tr!("of these with news", "davon mit Neuem").to_string(), n(news)),
            (tr!("With missing parts", "Mit fehlenden Teilen").to_string(), n(lacking)),
            (tr!("Size of the tables", "Größe der Tische").to_string(), size(bytes)),
            (tr!("Source", "Quelle").to_string(), self.source.trim().to_string()),
        ];
        report::Report { title: format!("VPX Migrator – {}", self.profiles.name(self.profiles.active)), summary, head, rows }
    }

    fn save_report(&mut self) {
        let name = scan::folder_name(&trf!("Report {}", "Bericht {}", self.profiles.name(self.profiles.active)));
        let dialog = rfd::FileDialog::new().add_filter(tr!("Page (.html)", "Seite (.html)"), &["html"]).add_filter(tr!("Table for Excel (.csv)", "Tabelle für Excel (.csv)"), &["csv"]).set_file_name(format!("{name}.html"));
        let Some(file) = dialog.save_file() else { return };
        let report = self.report();
        let text = if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) { report.csv() } else { report.html() };
        match std::fs::write(&file, text) {
            Ok(()) => self.msg(theme::green(), trf!("✔ Report on {} tables saved: {}", "✔ Bericht über {} Tische gespeichert: {}", report.rows.len(), file.display())),
            Err(e) => self.msg(theme::red(), format!("✖ {}: {e}", file.display())),
        }
    }

    /// Checks the target folder in the background and shows the result in a window
    fn start_check(&mut self) {
        let Some(target) = &self.target_data else { return };
        let folders: Vec<_> = target.folders.iter().map(|f| (f.name.clone(), f.path.clone(), f.tables.clone())).collect();
        self.check_gen += 1;
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        self.check = Some(Check { generation: self.check_gen, done: done.clone(), all: folders.len(), result: None });
        let (generation, tx, ctx) = (self.check_gen, self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut cache = script::Cache::load(config_file().map(|f| f.with_file_name("scripts.tsv")));
            let result = check::check(&folders, &mut cache, size, &done);
            cache.save();
            let _ = tx.send(ScanMsg::Check(generation, result));
            ctx.request_repaint();
        });
    }

    fn check_window(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.check else { return };
        let (mut open, mut again, mut show) = (true, false, None);
        let covered = self.info.is_some() || self.delete_ask.is_some() || !self.pending.is_empty() || egui::Popup::is_any_open(ctx);
        egui::Window::new(RichText::new(tr!("Check of the target folder", "Prüfung des Zielordners")).strong().color(theme::orange()))
            .id(Id::unique("check"))
            .open(&mut open)
            .collapsible(false)
            .default_size([700.0, 460.0])
            .min_size([320.0, 200.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                let Some(all) = &c.result else {
                    let done = c.done.load(Ordering::Relaxed);
                    ui.add(egui::ProgressBar::new(done as f32 / c.all.max(1) as f32).fill(theme::teal()).text(RichText::new(trf!("{done} of {} folders", "{done} von {} Foldern", c.all)).strong().color(Color32::BLACK)));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                };
                // folders deleted since then are done with
                let list: Vec<&check::Folder> = all.iter().filter(|f| self.target_data.as_ref().is_none_or(|t| t.folders.iter().any(|x| x.path == f.path))).collect();
                let bad = list.iter().filter(|f| f.issues.iter().any(|i| i.bad)).count();
                ui.horizontal(|ui| {
                    if list.is_empty() {
                        ui.label(RichText::new(trf!("✔ {} folders checked, nothing found", "✔ {} Folder geprüft, nichts gefunden", c.all)).color(theme::green()));
                    } else {
                        ui.label(RichText::new(trf!("{} folders checked:", "{} Folder geprüft:", c.all)).color(theme::text()));
                        ui.label(RichText::new(trf!("{bad} with errors", "{bad} mit Fehlern")).color(if bad > 0 { theme::red() } else { theme::gray() }));
                        ui.label(RichText::new(trf!("{} with notes", "{} mit Hinweisen", list.len() - bad)).color(theme::yellow()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        again = theme::button(ui, !self.target_scanning && !self.scripts_busy, tr!("Check again", "Erneut prüfen"));
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for f in &list {
                        let r = ui.add(egui::Label::new(RichText::new(&f.name).strong().color(theme::strong())).truncate().sense(Sense::click()));
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr!("click: what is in the folder", "Klick: was in dem Folder liegt")).clicked() {
                            show = Some(f.path.clone());
                        }
                        for i in &f.issues {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(14.0);
                                ui.label(RichText::new(format!("{} {}", if i.bad { "✖" } else { "•" }, i.text)).color(if i.bad { theme::red() } else { theme::yellow() }));
                            });
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        if show.is_some() {
            self.info = show;
        }
        if again {
            self.start_check();
        } else if !open || (!covered && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.check = None;
        }
    }

    // ---------- tables that belong together ----------

    /// Looks for the source tables that belong together and shows them in a window
    fn start_grouping(&mut self) {
        let none = HashMap::new();
        let aliases = self.pinmame.data.as_ref().map_or(&none, |p| &p.aliases);
        let tables: Vec<groups::Table> = self
            .sources
            .iter()
            .map(|t| {
                let key = t.stem.to_lowercase();
                let rom = self.scripts.get(&key).and_then(|s| s.rom.clone()).filter(|r| !r.is_empty()).or_else(|| self.popper.get(&key).map(|g| g.rom.clone())).unwrap_or_default();
                let (rom, base) = groups::roms(&rom, aliases);
                groups::Table { name: t.stem.clone(), rom, base }
            })
            .collect();
        let list = groups::find(&tables)
            .into_iter()
            .map(|g| {
                // the main table: one already migrated as such, one already migrated, else by the names
                let sure = g.sure();
                let place: Vec<Option<bool>> = g.tables.iter().map(|&(i, _)| self.placement(&self.sources[i]).map(|(_, main)| main)).collect();
                let able: Vec<usize> = (0..g.tables.len()).filter(|&k| g.tables[k].1 || !sure).collect();
                let names: Vec<&str> = able.iter().map(|&k| tables[g.tables[k].0].name.as_str()).collect();
                let (best, clear) = groups::main_table(&names);
                let there = place.iter().position(|p| *p == Some(true)).or(place.iter().position(|p| p.is_some()));
                GroupRow {
                    main: there.unwrap_or(able[best]),
                    clear: clear || there.is_some(),
                    sure,
                    tables: g.tables.iter().map(|&(i, sure)| GroupTable { vpx: self.sources[i].vpx.clone(), rom: tables[i].rom.clone(), sure, ticked: sure }).collect(),
                }
            })
            .collect();
        self.groups = Some(Grouping { list, filter: String::new(), suggestions: true });
    }

    fn groups_window(&mut self, ctx: &egui::Context) {
        let Some(mut g) = self.groups.take() else { return };
        let (mut open, mut start) = (true, false);
        // the tables may have been read again since: found by their files
        let index: HashMap<&Path, usize> = self.sources.iter().enumerate().map(|(i, t)| (t.vpx.as_path(), i)).collect();
        let mut jobs: Vec<(PathBuf, Vec<usize>)> = Vec::new();
        let covered = self.info.is_some() || self.delete_ask.is_some() || !self.pending.is_empty() || egui::Popup::is_any_open(ctx);
        let area = ctx.content_rect();
        egui::Window::new(RichText::new(tr!("Tables that belong together", "Zusammengehörende Tische")).strong().color(theme::pink()))
            .id(Id::unique("groups"))
            .open(&mut open)
            .collapsible(false)
            .default_size([(area.width() - 60.0).min(860.0), (area.height() - 90.0).min(620.0)])
            .min_size([420.0, 240.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(area.center())
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr!("Each group goes into one folder with the name of its main table (●).", "Jede Gruppe kommt in einen Folder, der wie ihr Haupttisch (●) heißt.")).color(theme::text()));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut g.filter).hint_text("Filter ...").desired_width(150.0));
                    ui.checkbox(&mut g.suggestions, tr!("Suggestions", "Vorschläge")).on_hover_text(tr!("also show tables with only the same ROM, or only the same title and year", "auch Tische zeigen, bei denen nur die ROM oder nur Titel und Jahr gleich sind"));
                    if theme::button(ui, true, tr!("Tick sure ones", "Sichere anhaken")) {
                        g.list.iter_mut().flat_map(|r| &mut r.tables).for_each(|t| t.ticked |= t.sure);
                    }
                    if theme::button(ui, true, tr!("Tick none", "Keine anhaken")) {
                        g.list.iter_mut().flat_map(|r| &mut r.tables).for_each(|t| t.ticked = false);
                    }
                });
                ui.separator();
                let filter = g.filter.trim().to_lowercase();
                let height = (ui.available_height() - 42.0).max(80.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(height).show(ui, |ui| {
                    let mut section = None;
                    for (n, row) in g.list.iter_mut().enumerate() {
                        let at: Vec<Option<usize>> = row.tables.iter().map(|t| index.get(t.vpx.as_path()).copied()).collect();
                        let placed: Vec<Option<PathBuf>> = at.iter().map(|i| i.and_then(|i| self.placement(&self.sources[i])).map(|(f, _)| f)).collect();
                        let open_ones = (0..at.len()).filter(|&k| at[k].is_some() && placed[k].is_none()).count();
                        let folders: std::collections::HashSet<&PathBuf> = placed.iter().take(row.sure_count()).flatten().collect();
                        // all migrated: done, unless tables that belong together are in several folders
                        if open_ones == 0 && folders.len() < 2 {
                            continue;
                        }
                        // the main table can be unticked, or migrated meanwhile
                        if placed.iter().any(|p| p.is_some()) {
                            if placed[row.main].is_none() {
                                row.main = placed.iter().position(|p| p.is_some()).unwrap_or(row.main);
                            }
                        } else if !row.tables[row.main].ticked {
                            let on: Vec<usize> = (0..at.len()).filter(|&k| row.tables[k].ticked).collect();
                            if !on.is_empty() {
                                let names: Vec<String> = on.iter().map(|&k| row.name(k)).collect();
                                let (best, clear) = groups::main_table(&names.iter().map(String::as_str).collect::<Vec<_>>());
                                (row.main, row.clear) = (on[best], clear);
                            }
                        }
                        let ticked: Vec<bool> = (0..at.len()).map(|k| row.tables[k].ticked && at[k].is_some()).collect();
                        let job = groups::migration(row.main, &ticked, &placed);
                        let main_name = row.name(row.main);
                        let dest = job.as_ref().and_then(|j| j.0.clone()).or(placed[row.main].clone()).unwrap_or_else(|| Path::new(self.target.trim()).join(scan::folder_name(&main_name)));
                        let folder = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let exists = self.target_data.as_ref().is_some_and(|t| t.folders.iter().any(|f| f.path == dest));
                        // what is ticked is migrated even when the filter hides it: the sum below counts it
                        if let Some((_, list)) = &job {
                            jobs.push((dest, list.iter().filter_map(|&k| at[k]).collect()));
                        }
                        if !row.sure && !g.suggestions || !filter.is_empty() && !row.tables.iter().any(|t| t.vpx.to_string_lossy().to_lowercase().contains(&filter) || t.rom.contains(&filter)) {
                            continue;
                        }
                        if section != Some(row.sure) {
                            section = Some(row.sure);
                            let (text, color) = if row.sure {
                                (tr!("Belong together: same ROM or maker and year, and same title", "Gehören zusammen: gleiche ROM oder Hersteller und Jahr, und gleicher Titel"), theme::green())
                            } else {
                                (tr!("Suggestions: only the same ROM, or only the same title and year", "Vorschläge: nur gleiche ROM oder nur gleicher Titel und Jahr"), theme::yellow())
                            };
                            ui.add_space(4.0);
                            ui.label(RichText::new(text).strong().color(color));
                            ui.add_space(4.0);
                        }
                        ui.push_id(n, |ui| {
                            ui.horizontal(|ui| {
                                let own = if row.sure { row.sure_count() } else { row.tables.len() };
                                let mut all = row.tables.iter().any(|t| t.ticked);
                                if ui.add_enabled(open_ones > 0, egui::Checkbox::without_text(&mut all)).on_hover_text(tr!("the whole group", "die ganze Gruppe")).clicked() {
                                    row.tables.iter_mut().enumerate().for_each(|(k, t)| t.ticked = all && k < own);
                                }
                                let (text, color) = if open_ones == 0 {
                                    (tr!("already migrated into separate folders, they stay there", "schon in getrennten Foldern, sie bleiben dort").to_string(), theme::gray())
                                } else if exists {
                                    (trf!("→ folder \"{folder}\"", "→ Folder „{folder}“"), theme::cyan())
                                } else {
                                    (trf!("→ new folder \"{folder}\"", "→ neuer Folder „{folder}“"), theme::orange())
                                };
                                ui.add(egui::Label::new(RichText::new(text).strong().color(if job.is_some() { color } else { theme::gray() })).truncate());
                                if !row.clear && job.is_some() {
                                    ui.label(RichText::new(tr!("main table?", "Haupttisch?")).size(11.0).color(theme::yellow())).on_hover_text(tr!("two tables are just as good for it: please check", "zwei Tische kommen gleich gut dafür in Frage: bitte prüfen"));
                                }
                            });
                            let any_placed = placed.iter().any(|p| p.is_some());
                            for k in 0..row.tables.len() {
                                let Some(i) = at[k] else { continue };
                                let t = &self.sources[i];
                                ui.horizontal(|ui| {
                                    ui.add_space(24.0);
                                    if placed[k].is_some() {
                                        ui.add_enabled(false, egui::Checkbox::without_text(&mut true));
                                    } else {
                                        ui.checkbox(&mut row.tables[k].ticked, "");
                                    }
                                    // with migrated tables in the group, the folder is one of theirs
                                    let r = ui.add_enabled(any_placed == placed[k].is_some(), egui::RadioButton::new(row.main == k, ""));
                                    if r.on_hover_text(tr!("main table: gives the folder its name", "Haupttisch: gibt dem Folder den Namen")).clicked() {
                                        (row.main, row.clear) = (k, true);
                                        row.tables[k].ticked = true;
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(size(t.size)).size(11.0).color(theme::gray()));
                                        ui.label(RichText::new(&row.tables[k].rom).size(11.0).color(theme::cyan()));
                                        if let Some(f) = &placed[k] {
                                            let f = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                            ui.label(RichText::new(tr!("✔ migrated", "✔ migriert")).size(11.0).color(theme::green())).on_hover_text(f);
                                        }
                                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            let color = if placed[k].is_some() || row.tables[k].ticked { theme::strong() } else { theme::gray() };
                                            ui.add(egui::Label::new(RichText::new(&t.stem).color(color)).truncate());
                                        });
                                    });
                                });
                            }
                        });
                        ui.add_space(6.0);
                    }
                    if section.is_none() {
                        ui.label(RichText::new(tr!("nothing found", "nichts gefunden")).color(theme::gray()));
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let n: usize = jobs.iter().map(|j| j.1.len()).sum();
                    let bytes: u64 = jobs.iter().flat_map(|j| &j.1).map(|&i| self.sources[i].size).sum();
                    start = theme::button(ui, n > 0 && !self.reading() && Path::new(self.target.trim()).is_dir(), &trf!("Migrate ({n})", "Migrieren ({n})"));
                    let r = ui.label(RichText::new(trf!("{n} tables into {} folders, {}", "{n} Tische in {} Folder, {}", jobs.len(), size(bytes))).color(theme::text()));
                    r.on_hover_text(tr!("the size of the tables; media, ROMs and PuP packs come on top", "die Größe der Tische; Medien, ROMs und PuP-Packs kommen dazu"));
                });
            });
        if start {
            self.new_batch(jobs.iter().map(|j| j.1.len()).sum());
            for (dest, tables) in jobs {
                for i in tables {
                    self.request_copy(i, dest.clone());
                }
            }
        } else if open && (covered || !ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.groups = Some(g);
        }
    }

    /// A migrated table with something new in the source, or with files missing in its folder
    fn has_news(&self, t: &SourceTable) -> bool {
        self.updates.contains_key(&t.stem.to_lowercase()) && self.placement(t).is_some()
    }

    /// What is new in the source for the table file 'vpx' in a target folder (empty: it is up to date). None if it does
    /// not come from the source folder in use. 'sources': the source tables by the names of their files
    fn table_news(&self, sources: &HashMap<String, &SourceTable>, folder: &Path, vpx: &str) -> Option<&[String]> {
        let t = sources.get(&vpx.to_lowercase())?;
        self.placement(t).filter(|(f, _)| f == folder)?;
        Some(self.updates.get(&t.stem.to_lowercase()).map_or(&[], |n| n.as_slice()))
    }

    /// Compares the migrated tables with their source in the background, when something changed
    fn check_updates(&mut self) {
        if self.opts != self.updates_opts {
            self.updates_opts = self.opts.clone();
            self.updates_dirty = true;
        }
        if !self.updates_dirty || self.source_scanning || self.target_scanning || self.media.busy || self.pinmame.busy || self.vpmu.busy || self.pup.busy || self.studio.busy || self.scripts_busy || self.renaming {
            return;
        }
        self.updates_dirty = false;
        self.updates_gen += 1;
        let Some(target) = &self.target_data else {
            self.updates.clear();
            return;
        };
        // the plan of every migrated table, for the folder it is in (made here: needs no file access)
        let _ = target;
        struct Check {
            table: String,
            files: Vec<(PathBuf, PathBuf)>,
            folder: PathBuf,
            aliases: Vec<alias::Alias>,
            info: Option<info::Work>,
        }
        let mut jobs: Vec<Check> = Vec::new();
        let mut to_note: Vec<(PathBuf, Link)> = Vec::new();
        for t in &self.sources {
            let Some((folder, main)) = self.placement(t) else { continue };
            if self.links.get(&t.vpx).is_none_or(|l| l.folder != folder) {
                to_note.push((t.vpx.clone(), Link { folder: folder.clone(), main }));
            }
            let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let plan = self.plan_for(t, &name, main);
            let files = plan.items.into_iter().map(|(_, i)| (i.src, folder.join(i.rel))).collect();
            jobs.push(Check { table: t.stem.to_lowercase(), files, folder, aliases: plan.aliases, info: plan.info });
        }
        // tables migrated by an older version: their folder and role are noted now
        for (src, link) in to_note {
            self.links.set(&src, link);
        }
        let (generation, tx, ctx) = (self.updates_gen, self.scan_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let updates = jobs
                .into_iter()
                .filter_map(|c| {
                    let mut news = plan::changes(&c.files);
                    news.extend(alias::describe(&alias::missing(&c.folder, &c.aliases)));
                    news.extend(c.info.and_then(|i| i.news(&c.folder)));
                    (!news.is_empty()).then_some((c.table, news))
                })
                .collect();
            let _ = tx.send(ScanMsg::Updates(generation, updates));
            ctx.request_repaint();
        });
    }

    /// Starts a table with the VPX exe of the configuration
    fn launch(&mut self, table: &Path) {
        let exe = PathBuf::from(self.vpx_exe.trim());
        if !exe.is_file() {
            self.msg(theme::red(), tr!("To start a table, first set the path of the VPX exe.", "Zum Starten zuerst den Pfad zum VPX Exe eintragen."));
            return;
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("-play").arg(table);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        match cmd.spawn() {
            Ok(_) => self.msg(theme::cyan(), trf!("▶ Starting {}", "▶ Starte {}", table.display())),
            Err(e) => self.msg(theme::red(), format!("✖ {}: {e}", exe.display())),
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(b) = &self.busy {
                if theme::action_button(ui, true, tr!("Cancel", "Abbrechen")) {
                    self.cancel.store(true, Ordering::Relaxed);
                }
                let waiting = self.outstanding.saturating_sub(1);
                if waiting > 0 {
                    ui.label(RichText::new(trf!("+{waiting} waiting", "+{waiting} warten")).color(theme::yellow()));
                }
                let fraction = if b.total > 0 { b.done as f32 / b.total as f32 } else { 0.0 };
                let text = format!("{}   {}   {} / {}", b.table, b.file, size(b.done), size(b.total));
                ui.add(egui::ProgressBar::new(fraction).fill(theme::teal()).text(RichText::new(text).strong().color(Color32::BLACK)));
            } else if self.outstanding > 0 {
                ui.spinner();
            } else {
                match self.path_status().into_iter().find(|(color, _)| *color == theme::yellow()) {
                    Some((color, text)) => ui.label(RichText::new(text).color(color)),
                    None => ui.label(RichText::new(tr!("Ready", "Bereit")).color(theme::gray())),
                };
                if !self.log.is_empty() && theme::button(ui, true, tr!("Clear log", "Protokoll leeren")) {
                    self.log.clear();
                }
            }
        });
        egui::ScrollArea::vertical().id_salt("log").stick_to_bottom(true).auto_shrink([false, false]).max_height(120.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (color, line) in &self.log {
                ui.label(RichText::new(line).monospace().color(*color));
            }
        });
    }

    /// The name of the dragged table follows the mouse
    fn drag_label(&self, ctx: &egui::Context) {
        let Some(d) = egui::DragAndDrop::payload::<DragTables>(ctx) else { return };
        let text = match d.0.as_slice() {
            [i] => match self.sources.get(*i) {
                Some(t) => t.stem.clone(),
                None => return,
            },
            many => trf!("{} tables", "{} Tische", many.len()),
        };
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("drag_label")));
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0), theme::strong());
        let rect = egui::Rect::from_min_size(pos + Vec2::new(14.0, 6.0), galley.size()).expand2(Vec2::new(10.0, 5.0));
        painter.rect(rect, 8.0, theme::drag(), egui::Stroke::new(1.5, theme::pink()), egui::StrokeKind::Outside);
        painter.galley(rect.min + Vec2::new(10.0, 5.0), galley, theme::strong());
    }
}

/// One line of the info window: the name, indented and in the color of its kind, and the size at the right
fn info_line(ui: &mut egui::Ui, l: &tree::Line, height: f32) {
    let color = if l.table {
        theme::strong()
    } else {
        match l.top.to_lowercase().as_str() {
            "" => theme::teal(),
            "medias" => theme::orange(),
            "pinmame" => theme::cyan(),
            "altsound" | "altcolor" | "serum" => theme::yellow(),
            "pupvideos" => theme::pink(),
            "music" => theme::orange(),
            // the folders of FlexDMD / UltraDMD
            t if t.contains("dmd") || t.ends_with(".flex") => theme::green(),
            _ => theme::text(),
        }
    };
    let mut text = RichText::new(&l.text).color(color);
    if l.dir || l.table {
        text = text.strong();
    }
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), height), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new(&l.size).color(theme::gray()));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(16.0 * l.depth as f32);
            // a name that is too long is cut; hovering shows it all
            ui.add(egui::Label::new(text).truncate());
        });
    });
}

#[derive(Clone, Copy)]
enum Kind {
    Folder,
    Exe,
    Database,
}

/// The file dialog for a row of the configuration, opened where the current value points
fn pick(kind: Kind, current: &str) -> Option<String> {
    let current = Path::new(current.trim());
    let start = if current.is_dir() { Some(current) } else { current.parent().filter(|p| p.is_dir()) };
    let mut dialog = rfd::FileDialog::new();
    if let Some(s) = start {
        dialog = dialog.set_directory(s);
    }
    let picked = match kind {
        Kind::Folder => dialog.pick_folder(),
        Kind::Exe if cfg!(windows) => dialog.add_filter(tr!("Program", "Programm"), &["exe"]).pick_file(),
        Kind::Exe => dialog.pick_file(),
        Kind::Database => dialog.add_filter(tr!("Database of Popper, PinballX or PinballY", "Datenbank von Popper, PinballX oder PinballY"), &["db", "xml"]).add_filter(tr!("All files", "Alle Dateien"), &["*"]).pick_file(),
    };
    picked.map(|p| p.display().to_string())
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.follow_paths();
        self.poll();
        self.check_updates();
        if self.busy.is_some() || self.source_scanning || self.target_scanning || self.scripts_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        metal::background(root, &mut self.metal);
        egui::Panel::top("top").show_separator_line(false).frame(metal::panel()).show(root, |ui| {
            ui.add_space(4.0);
            self.header(ui);
            ui.add_space(4.0);
            self.switches(ui);
            ui.add_space(2.0);
            theme::groove(ui);
        });
        egui::Panel::bottom("status").show_separator_line(false).frame(metal::panel()).show(root, |ui| {
            theme::groove(ui);
            self.status_bar(ui);
        });
        egui::CentralPanel::default().frame(metal::panel()).show(root, |ui| {
            ui.columns(2, |cols| {
                self.source_list(&mut cols[0]);
                self.target_list(&mut cols[1]);
            });
        });
        self.setup_window(&ctx);
        self.names_window(&ctx);
        self.check_window(&ctx);
        self.groups_window(&ctx);
        self.info_window(&ctx);
        self.conflict_dialog(&ctx);
        self.delete_dialog(&ctx);
        self.drag_label(&ctx);
        self.save_config();
    }
}

fn main() -> eframe::Result {
    let (width, height, rgba) = theme::logo_rgba();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_icon(egui::IconData { rgba, width, height }).with_inner_size([1200.0, 820.0]).with_min_inner_size([780.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VPX Migrator",
        options,
        Box::new(|cc| {
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for sub in ["src", "dst/Bestehend", "vpx/VPinMAME/roms", "vpx/VPinMAME/nvram", "media/Wheel", "media/PlayField", "media/BackGlass", "media/Topper", "vpx/VPinMAME/altsound/dd_p7/sub", "vpx/VPinMAME/altcolor/dd_p7", "vpx/VPinMAME/altcolor/other", "pup/DrDudePack/videos"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        d
    }

    fn wait(rx: &Receiver<copy::Event>) -> Vec<copy::Event> {
        let mut out = Vec::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(20)).expect("event");
            let end = matches!(e, copy::Event::Done { .. } | copy::Event::Failed { .. } | copy::Event::Cancelled { .. });
            out.push(e);
            if end {
                return out;
            }
        }
    }

    fn rels(p: &plan::Plan) -> Vec<String> {
        let mut r: Vec<String> = p.items.iter().map(|(_, i)| &i.rel).chain(p.info.iter().map(|i| &i.rel)).map(|r| r.display().to_string().replace('\\', "/")).collect();
        r.sort();
        r
    }

    #[test]
    fn plan_scan_and_copy() {
        let d = temp("copy");
        let src = d.join("src");
        let w = |p: PathBuf, data: &[u8]| std::fs::write(p, data).unwrap();
        w(src.join("Dr. Dude (Bally 1990).vpx"), &vec![7u8; 9_000_000]);
        w(src.join("Dr. Dude (Bally 1990).directb2s"), b"b2s");
        w(src.join("Dr. Dude (Bally 1990).INI"), b"ini");
        w(src.join("Dr. Dude (Bally 1990).info"), b"info");
        w(src.join("Dr. Dude (Bally 1990).vbs"), b"vbs");
        w(src.join("Dr. Dude (Bally 1990).txt"), b"txt");
        w(src.join("Other (X 2000).vpx"), b"vpx");
        w(src.join("readme.txt"), b"x");
        for dir in ["DrDude.UltraDMD/sub", "OtherDMD", "music/Dudes", "music/Other"] {
            std::fs::create_dir_all(src.join(dir)).unwrap();
            w(src.join(dir).join("a.gif"), b"gif");
        }
        // in the folder beside the source, as collections with several categories have it
        std::fs::create_dir_all(d.join("other/music")).unwrap();
        w(d.join("other/music/One.mp3"), b"one");
        w(src.join("music/Two.mp3"), b"two");
        w(d.join("vpx/VPinballX.exe"), b"exe");
        w(d.join("vpx/VPinMAME/roms/dd_p7.zip"), b"rom");
        w(d.join("vpx/VPinMAME/nvram/dd_p7.nv"), b"nv");
        w(d.join("vpx/VPinMAME/altsound/dd_p7/altsound.csv"), b"csv");
        w(d.join("vpx/VPinMAME/altsound/dd_p7/sub/a.ogg"), b"ogg");
        w(d.join("vpx/VPinMAME/altcolor/dd_p7/dd_p7.cRZ"), b"serum");
        w(d.join("vpx/VPinMAME/altcolor/other/pin2dmd.pal"), b"pal");
        w(d.join("pup/DrDudePack/screens.pup"), b"pup");
        w(d.join("pup/DrDudePack/videos/intro.mp4"), b"mp4");
        // Popper names media after GameName
        w(d.join("media/Wheel/Dr Dude.png"), b"wheel");
        w(d.join("media/Wheel/Dr Dude.apng"), b"wheel");
        w(d.join("media/PlayField/Dr Dude.mp4"), b"pf");
        w(d.join("media/Topper/Dr Dude.mp4"), b"top");

        let tables = scan::scan_source(&src).unwrap();
        assert_eq!(tables.len(), 2);
        let t = &tables[0];
        assert_eq!(t.stem, "Dr. Dude (Bally 1990)");
        assert_eq!(t.companion_text(), "directb2s info ini txt vbs");

        let game = Game { name: "Dr Dude".into(), display: "Dr. Dude".into(), rom: "dd_p7".into(), title: None, facts: None };
        let media = scan::scan_media(&d.join("media")).unwrap();
        let pm_dir = scan::default_pinmame_dir(&d.join("vpx/VPinballX.exe")).expect("VPinMAME beside the exe");
        let pm = scan::scan_pinmame(&pm_dir).unwrap();
        assert!(scan::scan_pinmame(&d.join("missing")).is_err());
        assert_eq!(pm.altcolor.get("dd_p7"), Some(&("dd_p7".to_string(), true)));
        assert_eq!(pm.altcolor.get("other"), Some(&("other".to_string(), false)));
        let pup = scan::scan_pup(&d.join("pup")).unwrap();
        let script = ScriptInfo { rom: None, pup: vec!["drdudepack".into()], folders: vec!["drdude.ultradmd".into(), "notthere.ultradmd".into(), "music".into()], music: vec!["dudes".into(), "one.mp3".into(), "absent".into()], plays: Some("dudes".into()) };
        let all = plan::Sources { game: Some(&game), script: Some(&script), media: Some(&media), pinmame: Some(&pm), pup: Some(&pup), vpmu: None, studio: None, names: None };
        let mut o = plan::Options::default();
        o.nvram = true;
        let folder = scan::folder_name(&t.stem);
        let p = plan::plan(t, &folder, true, all, &o);
        assert_eq!(
            rels(&p),
            [
                "Dr. Dude (Bally 1990).directb2s",
                "Dr. Dude (Bally 1990).info",
                "Dr. Dude (Bally 1990).ini",
                "Dr. Dude (Bally 1990).txt",
                "Dr. Dude (Bally 1990).vbs",
                "Dr. Dude (Bally 1990).vpx",
                "DrDude.UltraDMD",
                "altsound/dd_p7",
                "medias/(Playfield) Dr. Dude (Bally 1990).mp4",
                "medias/(Wheel) Dr. Dude (Bally 1990).apng",
                "medias/(Wheel) Dr. Dude (Bally 1990).png",
                "music/Dudes",
                "music/One.mp3",
                "pinmame/nvram/dd_p7.nv",
                "pinmame/roms/dd_p7.zip",
                "pupvideos/DrDudePack",
                "serum/dd_p7",
            ]
        );
        assert_eq!(p.missing, ["kein Backglass-Video"]);

        // switched off parts are left out
        let mut few = plan::Options::default();
        (few.ini, few.info, few.vbs, few.other, few.rom, few.media) = (false, false, false, false, false, [false; MEDIA.len()]);
        few.flex = false;
        few.music = false;
        (few.altsound, few.altcolor, few.pup) = (false, false, false);
        let p2 = plan::plan(t, "Anderer Ordner", true, all, &few);
        // as a further table of a folder: backglass, .info and media named after the table, not the folder
        let side = plan::plan(t, "Gemeinsam", false, all, &o);
        let side_rels = rels(&side);
        for r in ["Dr. Dude (Bally 1990).directb2s", "Dr. Dude (Bally 1990).info", "medias/(Wheel) Dr. Dude (Bally 1990).apng", "pinmame/roms/dd_p7.zip"] {
            assert!(side_rels.contains(&r.to_string()), "{r} in {side_rels:?}");
        }
        assert!(!side_rels.iter().any(|r| r.contains("Gemeinsam")), "{side_rels:?}");
        assert_eq!(rels(&p2), ["Anderer Ordner.directb2s", "Dr. Dude (Bally 1990).vpx"]);

        // copy
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = copy::spawn(cancel.clone(), egui::Context::default());
        let dest = d.join("dst").join(&folder);
        let files: Vec<(PathBuf, PathBuf)> = p.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
        tx.send(copy::Job { table: t.stem.clone(), dest: dest.clone(), files: files.clone(), aliases: Vec::new(), info: p.info, overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 19, skipped: 0, .. })));
        assert_eq!(std::fs::metadata(dest.join("Dr. Dude (Bally 1990).vpx")).unwrap().len(), 9_000_000);
        assert_eq!(std::fs::read(dest.join("pinmame/roms/dd_p7.zip")).unwrap(), b"rom");
        assert_eq!(std::fs::read(dest.join("medias/(Wheel) Dr. Dude (Bally 1990).apng")).unwrap(), b"wheel");
        assert_eq!(std::fs::read(dest.join("altsound/dd_p7/sub/a.ogg")).unwrap(), b"ogg");
        assert_eq!(std::fs::read(dest.join("serum/dd_p7/dd_p7.cRZ")).unwrap(), b"serum");
        assert_eq!(std::fs::read(dest.join("DrDude.UltraDMD/sub/a.gif")).unwrap(), b"gif");
        assert!(!dest.join("OtherDMD").exists() && !dest.join("music/Other").exists() && !dest.join("music/Two.mp3").exists());
        assert!(dest.join("music/Dudes/a.gif").is_file() && dest.join("music/One.mp3").is_file());
        assert_eq!(std::fs::read(dest.join("pupvideos/DrDudePack/videos/intro.mp4")).unwrap(), b"mp4");
        let m_src = std::fs::metadata(src.join("Dr. Dude (Bally 1990).vpx")).unwrap().modified().unwrap();
        let m_dst = std::fs::metadata(dest.join("Dr. Dude (Bally 1990).vpx")).unwrap().modified().unwrap();
        assert_eq!(m_src, m_dst);

        // nothing new in the source right after the migration
        let abs: Vec<(PathBuf, PathBuf)> = files.iter().map(|(s, r)| (s.clone(), dest.join(r))).collect();
        assert!(plan::changes(&abs).is_empty());
        // a newer .ini in the source, and a file not migrated yet
        std::thread::sleep(Duration::from_millis(2100));
        w(src.join("Dr. Dude (Bally 1990).INI"), b"ini v2");
        let mut more = abs.clone();
        more.push((d.join("media/Topper/Dr Dude.mp4"), dest.join("medias/(Topper) Dr. Dude (Bally 1990).mp4")));
        assert_eq!(plan::changes(&more), ["in der Quelle neuer: Dr. Dude (Bally 1990).ini", "noch nicht migriert: (Topper) Dr. Dude (Bally 1990).mp4"]);
        // a new file in a PuP pack: only that file is new
        w(d.join("pup/DrDudePack/videos/new.mp4"), b"new");
        let ch = plan::changed(&abs);
        assert_eq!(ch.len(), 2);
        assert!(ch.iter().any(|c| c.missing && c.dst.ends_with("pupvideos/DrDudePack/videos/new.mp4")));
        assert!(plan::describe(&abs, &ch).contains(&format!("pupvideos{}DrDudePack: 1 Datei(en) – 1 noch nicht migriert", std::path::MAIN_SEPARATOR)));

        // again without overwrite: only the new PuP file is copied, the rest is skipped
        tx.send(copy::Job { table: "x".into(), dest: dest.clone(), files: files.clone(), aliases: Vec::new(), info: None, overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 1, skipped: 18, .. })));
        let other = &tables[1];
        let po = plan::plan(other, "Bestehend", true, plan::Sources { media: Some(&media), pinmame: Some(&pm), pup: Some(&pup), ..Default::default() }, &o);
        assert!(po.missing.iter().any(|m| m.contains("nicht in der Frontend-Datenbank")));
        let files_o: Vec<(PathBuf, PathBuf)> = po.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
        tx.send(copy::Job { table: "y".into(), dest: d.join("dst/Bestehend"), files: files_o, aliases: Vec::new(), info: None, overwrite: true }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 1, .. })));

        let target = scan::scan_target(&d.join("dst")).unwrap();
        assert_eq!(target.folders.len(), 2);
        assert!(target.vpx_names.contains_key("dr. dude (bally 1990).vpx"));

        // cancel: nothing is left behind of a new folder
        let dest2 = d.join("dst").join("Cancelled");
        cancel.store(true, Ordering::Relaxed);
        tx.send(copy::Job { table: "c".into(), dest: dest2.clone(), files, aliases: Vec::new(), info: None, overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Cancelled { .. })));
        assert!(!dest2.exists());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!cancel.load(Ordering::Relaxed), "flag is reset after a cancel");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_states() {
        let (new, no): (&[String], &[String]) = (&["x.ini".to_string()], &[]);
        assert_eq!(folder_state(&[Some(no), Some(no)]), Some(true));
        // one table that is not up to date counts for the whole folder, also beside one that is not known
        assert_eq!(folder_state(&[Some(no), Some(new), Some(no)]), Some(false));
        assert_eq!(folder_state(&[None, Some(new)]), Some(false));
        // not called complete when it is not known, or empty
        assert_eq!((folder_state(&[Some(no), None]), folder_state(&[None]), folder_state(&[])), (None, None, None));
    }

    #[test]
    fn vpmu_roms() {
        let d = temp("vpmu");
        let w = |p: PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap()
        };
        w(d.join("src/Godzilla Pro (Stern 2021).vpx"));
        for f in ["pm/roms/godzilla.zip", "pm/roms/both_100.zip", "pm/nvram/godzilla_117.nv", "big/Godzilla_117.ZIP", "big/both_100.zip", "big/.jaws_102h.zip.YJ8lzy", "inst/roms/aiq_112h.zip", "empty/x.txt"] {
            w(d.join(f));
        }
        let pm = scan::scan_pinmame(&d.join("pm")).unwrap();
        let big = scan::scan_vpmu(&d.join("big")).unwrap();
        // one that is still being copied is not a ROM yet
        assert_eq!(big.len(), 2);
        assert_eq!(scan::scan_vpmu(&d.join("inst")).unwrap().len(), 1);
        assert!(scan::scan_vpmu(&d.join("empty")).is_err() && scan::scan_vpmu(&d.join("none")).is_err());

        let t = &scan::scan_source(&d.join("src")).unwrap()[0];
        let o = plan::Options { info: false, b2s: false, ini: false, nvram: true, pup: false, media: [false; MEDIA.len()], ..Default::default() };
        let script = |rom: &str| ScriptInfo { rom: Some(rom.into()), ..Default::default() };
        let table = "Godzilla Pro (Stern 2021).vpx";
        let (new, old) = (script("godzilla_117"), Game { name: String::new(), display: String::new(), rom: "godzilla".into(), title: None, facts: None });
        let of = |game: Option<&Game>, script: &ScriptInfo, pinmame: Option<&PinMame>, vpmu: Option<&Vpmu>, o: &plan::Options| {
            let p = plan::plan(t, &t.stem, true, plan::Sources { game, script: Some(script), pinmame, vpmu, ..Default::default() }, o);
            let from = p.items.iter().find(|(k, i)| *k == plan::Kind::Rom && i.rel.extension().is_some_and(|e| e == "zip")).map(|(_, i)| i.src.clone());
            (rels(&p), p.missing, from)
        };
        // found only there; what else PinMAME has of it comes along
        let (files, missing, from) = of(None, &new, Some(&pm), Some(&big), &o);
        assert_eq!(files, [table, "pinmame/nvram/godzilla_117.nv", "pinmame/roms/godzilla_117.zip"]);
        assert_eq!((missing.len(), from), (0, Some(d.join("big/Godzilla_117.ZIP"))));
        // the script counts, not the older game of that name in the frontend; no PinMAME folder is needed
        assert_eq!(of(Some(&old), &new, Some(&pm), Some(&big), &o).0, files);
        let (files, missing, _) = of(None, &new, None, Some(&big), &o);
        assert_eq!((files, missing.len()), (vec![table.to_string(), "pinmame/roms/godzilla_117.zip".into()], 0));
        // PinMAME's own ROM goes first, also when the frontend names another one
        assert_eq!(of(None, &script("both_100"), Some(&pm), Some(&big), &o).2, Some(d.join("pm/roms/both_100.zip")));
        // without the folder it is missing; without the switch it is not copied
        assert_eq!(of(None, &new, Some(&pm), None, &o).1.len(), 1);
        let (files, missing, _) = of(None, &new, Some(&pm), Some(&big), &plan::Options { rom: false, nvram: false, ..o.clone() });
        assert_eq!((files, missing.len()), (vec![table.to_string()], 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rom_aliases() {
        let d = temp("alias");
        let w = |p: PathBuf, data: &[u8]| std::fs::write(p, data).unwrap();
        w(d.join("src/Dr. Dude (Bally 1990).vpx"), b"vpx");
        w(d.join("vpx/VPinMAME/roms/dd_p7.zip"), b"rom");
        w(d.join("vpx/VPinMAME/nvram/dd_p7.nv"), b"nv");
        w(d.join("vpx/VPinMAME/vpmalias.TXT"), "\u{feff}# aliases\r\ndrdude,dd_p6 # first step\r\ndd_p6, dd_p7\r\n; comment\r\nbroken\r\n".as_bytes());
        let pm = scan::scan_pinmame(&d.join("vpx/VPinMAME")).unwrap();
        assert_eq!(pm.aliases.len(), 2);
        assert_eq!(pm.resolve("DrDude"), "dd_p7");
        assert_eq!(pm.resolve("dd_p7"), "dd_p7");
        assert_eq!(pm.rom_names("drdude"), ["dd_p7", "drdude"]);
        assert_eq!(pm.rom_found("drdude").as_deref(), Some("dd_p7"));
        assert_eq!(pm.rom_found("nothing"), None);

        let tables = scan::scan_source(&d.join("src")).unwrap();
        let t = &tables[0];
        let game = Game { name: "Dr Dude".into(), display: "Dr. Dude".into(), rom: "drdude".into(), title: None, facts: None };
        let all = plan::Sources { game: Some(&game), pinmame: Some(&pm), ..Default::default() };
        let mut o = plan::Options::default();
        o.nvram = true;
        o.media = [false; scan::MEDIA.len()];
        o.b2s = false;
        o.ini = false;
        let p = plan::plan(t, &t.stem, true, all, &o);
        // every table gets an .info
        assert_eq!(rels(&p), ["Dr. Dude (Bally 1990).info", "Dr. Dude (Bally 1990).vpx", "pinmame/nvram/dd_p7.nv", "pinmame/roms/dd_p7.zip"]);
        assert!(p.missing.is_empty(), "{:?}", p.missing);
        assert_eq!(p.notes.len(), 1);
        // a newer .ini is news (the .info has a comparison of its own, see info.rs)
        let side = |n: &str| (d.join("src").join(n), d.join("side").join(n));
        for n in ["a.ini"] {
            w(side(n).0, b"new content");
            std::fs::create_dir_all(d.join("side")).unwrap();
            w(side(n).1, b"old");
        }
        assert_eq!(plan::changes(&[side("a.ini")]), ["in der Quelle neuer: a.ini"]);
        std::fs::remove_file(side("a.ini").1).unwrap();
        assert_eq!(plan::changes(&[side("a.ini")]), ["noch nicht migriert: a.ini"]);
        // the line leads to the ROM itself, also over several aliases, and is written while copying
        assert_eq!(p.aliases, [("drdude".to_string(), "dd_p7".to_string())]);
        let dest = d.join("dst/Dr. Dude");
        let (tx, rx) = copy::spawn(Arc::new(AtomicBool::new(false)), egui::Context::default());
        let files: Vec<(PathBuf, PathBuf)> = p.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
        tx.send(copy::Job { table: "x".into(), dest: dest.clone(), files, aliases: p.aliases.clone(), info: None, overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 4, skipped: 0, .. })));
        assert_eq!(std::fs::read_to_string(dest.join("pinmame/alias.txt")).unwrap(), "drdude,dd_p7\n");
        assert!(alias::missing(&dest, &p.aliases).is_empty());
        // the frontend names the ROM itself, the script the alias
        let script = ScriptInfo { rom: Some("DrDude".into()), ..Default::default() };
        let direct = Game { rom: "dd_p7".into(), ..game.clone() };
        let p = plan::plan(t, &t.stem, true, plan::Sources { game: Some(&direct), script: Some(&script), pinmame: Some(&pm), ..Default::default() }, &o);
        assert_eq!(p.aliases, [("DrDude".to_string(), "dd_p7".to_string())]);
        // no alias, no file
        let p = plan::plan(t, &t.stem, true, plan::Sources { game: Some(&direct), pinmame: Some(&pm), ..Default::default() }, &o);
        assert!(p.aliases.is_empty() && p.notes.is_empty());

        // a split set is copied with its base; without the base this is told
        let roms = d.join("vpx/VPinMAME/roms");
        w(roms.join("antar2.zip"), &romsets::tests::zip(&[0x520eb401, 0x17ad38bf]));
        let antar = Game { rom: "antar2".into(), ..game.clone() };
        let split = |pm: &PinMame| plan::plan(t, &t.stem, true, plan::Sources { game: Some(&antar), pinmame: Some(pm), ..Default::default() }, &o);
        let p = split(&scan::scan_pinmame(&d.join("vpx/VPinMAME")).unwrap());
        assert_eq!(p.missing, ["Basis-ROM antar.zip nicht gefunden (antar2.zip braucht es)"]);
        w(roms.join("antar.zip"), &romsets::tests::zip(&[0xa6ce5667, 0xf6207f77, 0x2c954f1a, 0x6474b17f]));
        let p = split(&scan::scan_pinmame(&d.join("vpx/VPinMAME")).unwrap());
        assert_eq!(rels(&p), ["Dr. Dude (Bally 1990).info", "Dr. Dude (Bally 1990).vpx", "pinmame/roms/antar.zip", "pinmame/roms/antar2.zip"]);
        assert!(p.missing.is_empty());

        // a full set PinMAME does not know by its name is copied with the name of the ROM
        w(roms.join("sc_18.zip"), &romsets::tests::zip(&[0x1103f976, 0x4d5d5626, 0x2edf3aa8, 0x99e318e7, 0x9c8a23eb]));
        let cracker = Game { rom: "sc_18n11".into(), ..game.clone() };
        let pm = scan::scan_pinmame(&d.join("vpx/VPinMAME")).unwrap();
        let p = plan::plan(t, &t.stem, true, plan::Sources { game: Some(&cracker), pinmame: Some(&pm), ..Default::default() }, &o);
        assert_eq!(rels(&p), ["Dr. Dude (Bally 1990).info", "Dr. Dude (Bally 1990).vpx", "pinmame/roms/sc_18n11.zip"]);
        assert!(p.items.iter().any(|(_, i)| i.src.ends_with("sc_18.zip")));
        assert!(p.missing.is_empty() && p.notes.len() == 1, "{:?} {:?}", p.missing, p.notes);

        // an alias whose ROM is not there
        let game = Game { rom: "nix".into(), ..game };
        let mut pm2 = scan::scan_pinmame(&d.join("vpx/VPinMAME")).unwrap();
        pm2.aliases.insert("nix".into(), "nix_l1".into());
        let p = plan::plan(t, &t.stem, true, plan::Sources { game: Some(&game), pinmame: Some(&pm2), ..Default::default() }, &o);
        assert_eq!(p.missing, ["ROM nix_l1.zip (Alias nix) nicht gefunden"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_names() {
        assert_eq!(scan::folder_name("Dr. Dude (Bally 1990)"), "Dr. Dude (Bally 1990)");
        assert_eq!(scan::folder_name("What? A: Table..."), "What_ A_ Table");
    }

    /// The XML databases and media folders of PinballX and PinballY
    #[test]
    fn pinballx() {
        let d = temp("pinballx");
        let w = |rel: &str, data: &[u8]| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        // Windows-1252 (0xe4 = ä), a bare "&", an entity, an empty rom and a name with .vpx
        w("Databases/Visual Pinball/Visual Pinball.xml", b"<?xml version=\"1.0\" encoding=\"Windows-1252\"?>\r\n<menu>\r\n<!-- list -->\r\n<game name=\"tz_v2\"><description>Twilight Zone (Bally 1993)</description><rom>tz_94h</rom><enabled>True</enabled></game>\r\n<game name=\"Rock &amp; B\xe4r.vpx\"><description>Rock & B\xe4r: \"Live\" 1/2?</description><rom /></game>\r\n</menu>");
        // another list of the system: what the chosen file says goes first
        w("Databases/Visual Pinball/Originals.xml", "\u{feff}<menu><game name=\"TZ_V2\"><description>Other</description></game><game name=\"Mine\"><description>Mine (Ich 2020)</description></game></menu>".as_bytes());
        w("Databases/Visual Pinball/broken.xml", b"<menu><game");
        w("Databases/other/config.xml", b"<settings/>");
        let games = scan::read_games(&d.join("Databases/Visual Pinball/Visual Pinball.xml")).unwrap();
        assert_eq!(games.len(), 3);
        let tz = &games["tz_v2"];
        assert_eq!((tz.name.as_str(), tz.display.as_str(), tz.rom.as_str()), ("Twilight Zone (Bally 1993)", "Twilight Zone (Bally 1993)", "tz_94h"));
        let rock = &games["rock & bär"];
        assert_eq!((rock.name.as_str(), rock.display.as_str(), rock.rom.as_str()), ("Rock & Bär 'Live' 1;2", "Rock & Bär: \"Live\" 1/2?", ""));
        assert_eq!(games["mine"].name, "Mine (Ich 2020)");
        assert!(scan::read_games(&d.join("Databases/Visual Pinball/broken.xml")).is_err());
        assert!(scan::read_games(&d.join("Databases/other/config.xml")).is_err());
        assert!(scan::read_games(&d.join("Databases/missing.xml")).is_err());

        for (file, data) in [
            ("Wheel Images/Twilight Zone (Bally 1993).png", "wheel"),
            ("Table Videos/Twilight Zone (Bally 1993).mp4", "video"),
            // not used: there is a video
            ("Table Images/Twilight Zone (Bally 1993).png", "picture"),
            // used: there is no video
            ("Backglass Images/Twilight Zone (Bally 1993).jpg", "picture"),
            ("Table Audio/Twilight Zone (Bally 1993).mp3", "audio"),
            ("../Loading Videos/Twilight Zone (Bally 1993).mp4", "loading"),
            // the first page, whatever else there is
            ("../Flyer Images/Back/Twilight Zone (Bally 1993).jpg", "back"),
            ("../Flyer Images/Front/Twilight Zone (Bally 1993).jpg", "front"),
            ("../Instruction Cards/Twilight Zone (Bally 1993) 2.png", "card 2"),
            ("../Instruction Cards/Twilight Zone (Bally 1993) 1.png", "card 1"),
            ("../Instruction Cards/Twilight Zone (Bally 1993) 3.png", "card 3"),
            // other names with a number
            ("../Instruction Cards/Apollo 13.png", "apollo"),
        ] {
            w(&format!("Media/Visual Pinball/{file}"), data.as_bytes());
        }
        assert!(scan::scan_media(&d.join("Databases")).is_err());
        let media = scan::scan_media(&d.join("Media/Visual Pinball")).unwrap();
        assert_eq!(media.files, 12);

        w("Tables/tz_v2.vpx", b"vpx");
        let tables = scan::scan_source(&d.join("Tables")).unwrap();
        let o = plan::Options { media: [true; MEDIA.len()], ..Default::default() };
        let p = plan::plan(&tables[0], "tz_v2", true, plan::Sources { game: Some(tz), media: Some(&media), ..Default::default() }, &o);
        let medias: Vec<String> = rels(&p).into_iter().filter(|r| r.starts_with("medias")).map(|r| r.replace('\\', "/")).collect();
        for m in ["(Wheel) tz_v2.png", "(Playfield) tz_v2.mp4", "(Backglass) tz_v2.jpg", "(Audio) tz_v2.mp3", "(Loading) tz_v2.mp4", "(Flyer) tz_v2.jpg", "(Help) tz_v2.png"] {
            assert!(medias.contains(&format!("medias/{m}")), "{m} in {medias:?}");
        }
        assert_eq!(medias.len(), 7);
        let source = |kind: &str| std::fs::read_to_string(&p.items.iter().find(|(_, i)| i.rel.to_string_lossy().contains(kind)).unwrap().1.src).unwrap();
        assert_eq!((source("(Flyer)"), source("(Help)")), ("front".into(), "card 1".into()));
        // under the names the user has given the types
        let names = media_names::VPX.map(String::from);
        let p = plan::plan(&tables[0], "tz_v2", true, plan::Sources { game: Some(tz), media: Some(&media), names: Some(&names), ..Default::default() }, &o);
        for m in ["medias/(GameInfo) tz_v2.jpg", "medias/(GameHelp) tz_v2.png"] {
            assert!(rels(&p).iter().any(|r| r.replace('\\', "/") == m), "{m}");
        }
        let help = MEDIA.iter().position(|m| m.1 == "Help").unwrap();
        let find = |key: &str| media.find(help, &[key.to_string()], scan::Title::new(key).as_ref()).len();
        assert_eq!((find("apollo 13"), find("apollo"), find("twilight zone")), (1, 0, 1));
        assert!(plan::wheel(&tables[0], Some(tz), Some(&media)).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sorting() {
        let my = |n: &str| scan::maker_year(n).map(|(m, y)| format!("{m}|{y}"));
        assert_eq!(my("24 (Stern 2009)").as_deref(), Some("Stern|2009"));
        assert_eq!(my("Big Game (Stern) (1980) (JPSalas) (1.0.2)").as_deref(), Some("Stern|1980"));
        assert_eq!(my("301 Bullseye (Grand Products 1986) VPW 1.1").as_deref(), Some("Grand Products|1986"));
        assert_eq!(my("Fire (Mod) [Williams, 1987]").as_deref(), Some("Williams|1987"));
        assert_eq!((my("2001 Space"), my("Plain (v1234)"), my("X (9999)")), (None, None, None));
        // what has no key stays at the end in both directions
        let years = [Some(1990), None, Some(1970), Some(1990), None];
        let mut list = vec![0, 1, 2, 3, 4];
        sort_by(&mut list, false, |i| years[i]);
        assert_eq!(list, [2, 0, 3, 1, 4]);
        sort_by(&mut list, true, |i| years[i]);
        assert_eq!(list, [0, 3, 2, 1, 4]);
    }

    /// What PinballY writes: no XML header, the characters of Windows, short media names with a title, paths
    #[test]
    fn pinbally() {
        let d = temp("pinbally");
        let game = |file: &str, fields: &str| [b"\t<game name=\"", file.as_bytes(), b"\">\r\n", fields.as_bytes(), b"\r\n\t</game>\r\n"].concat();
        let mut xml = b"<menu>\r\n".to_vec();
        xml.extend(game("Ogre VPW 1.0", "<ipdbid>og1</ipdbid><description>ogre</description><type></type><rom></rom><manufacturer>VPW</manufacturer><year>2008</year><rating>0</rating><title>@</title>"));
        xml.extend(game("Sub\\Bot.vpx_Mod.vpx", "<description>AC/DC: Bot?</description><rom>bot_l1</rom><manufacturer>Maker</manufacturer><year>0</year><title>Bot &amp; Co</title><enabled>False</enabled>"));
        xml.extend(game("C:\\Tables\\plain.vpx", "<description>Plain (Bally 1990)</description><manufacturer>Midway</manufacturer><year>1990</year>"));
        xml.extend(b"</menu>\r\n\r\n");
        // "Ogre(TM) 2" with the one byte 0x99 of Windows-1252, which is not UTF-8
        let at = xml.iter().position(|b| *b == b'@').unwrap();
        xml.splice(at..=at, *b"Ogre\x99 2");
        let db = d.join("Visual Pinball X.xml");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&db, xml).unwrap();
        let games = scan::read_games(&db).unwrap();
        assert_eq!(games.len(), 3);
        let g = |file: &str| (games[file].name.as_str(), games[file].display.as_str(), games[file].rom.as_str());
        assert_eq!(g("ogre vpw 1.0"), ("ogre", "Ogre™ 2 (VPW 2008)", ""));
        assert_eq!(g("bot.vpx_mod"), ("AC;DC Bot", "Bot & Co (Maker)", "bot_l1"));
        assert_eq!(g("plain"), ("Plain (Bally 1990)", "Plain (Bally 1990)", ""));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Puts the .info of all tables of the collection VPX_SRC together, with the databases VPX_DB and VPX_STUDIO, and
    /// writes them into the folder VPX_OUT (run with --ignored)
    #[test]
    #[ignore]
    fn survey_infos() {
        let var = |n: &str| PathBuf::from(std::env::var(n).unwrap());
        let start = std::time::Instant::now();
        let games = scan::read_games(&var("VPX_DB")).unwrap();
        eprintln!("  {} games in {:?}", games.len(), start.elapsed());
        let start = std::time::Instant::now();
        let studio = Arc::new(studio::read(&var("VPX_STUDIO")).unwrap());
        eprintln!("  VPin Studio: {} tables in {:?}", studio.len(), start.elapsed());
        let out = var("VPX_OUT");
        std::fs::create_dir_all(&out).unwrap();
        let start = std::time::Instant::now();
        let (mut unknown, mut made) = (0, 0);
        for t in scan::scan_source(&var("VPX_SRC")).unwrap() {
            let game = games.get(&t.stem.to_lowercase());
            unknown += game.is_none() as usize;
            let p = plan::plan(&t, &t.stem, true, plan::Sources { game, studio: Some(&studio), ..Default::default() }, &plan::Options::default());
            let info = p.info.unwrap();
            made += info.src.is_none() as usize;
            assert!(info.write(&out).unwrap(), "{}", t.stem);
            assert_eq!(info.news(&out), None, "{}", t.stem);
            assert!(!info.write(&out).unwrap(), "{} changes again", t.stem);
        }
        eprintln!("  {unknown} not in the database, {made} without an .info in the source, {:?}", start.elapsed());
    }

    /// What is read from the XML database VPX_DB of a frontend (run with --ignored)
    #[test]
    #[ignore]
    fn survey_xml_database() {
        let games = scan::read_games(Path::new(&std::env::var("VPX_DB").unwrap())).unwrap();
        let mut list: Vec<_> = games.iter().collect();
        list.sort_by_key(|(file, _)| file.as_str());
        for (file, g) in &list {
            eprintln!("  {file} | {} | media {} | {}", g.display, g.name, g.rom);
        }
        eprintln!("  {} games, {} with a ROM", list.len(), list.iter().filter(|(_, g)| !g.rom.is_empty()).count());
    }

    /// Media whose names are only alike, as PinballX finds them
    #[test]
    fn similar_media_names() {
        let d = temp("similar");
        let w = |rel: &str, data: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        let game = |file: &str, description: &str| format!("<game name=\"{file}\"><description>{description}</description></game>");
        w("db/vp.xml", &format!("<menu>{}{}{}{}</menu>", game("big", "The Big Game (Stern 1980)"), game("st79", "Star Trek (Bally 1979)"), game("st13", "Star Trek (Stern 2013)"), game("trek", "Star Trek Voyage (Ich 2020)")));
        for f in ["Wheel Images/Big Game.png", "Wheel Images/Big Game 2 (Stern 1980).png", "Wheel Images/Star Trek.png", "Wheel Images/Star Trek (2013).png", "Table Videos/Big Game (Stern) (1980) (JPSalas) (1.0.2).f4v", "Table Videos/Big Game (Other) (1999).mp4", "Table Videos/About this folder.txt", "Table Images/big.png", "Table Images/- system -.png"] {
            w(&format!("media/{f}"), "x");
        }
        let games = scan::read_games(&d.join("db/vp.xml")).unwrap();
        let media = scan::scan_media(&d.join("media")).unwrap();
        assert_eq!(media.files, 7);
        let find = |i: usize, file: &str| -> Vec<String> {
            let g = &games[file];
            media.find(i, &[g.name.to_lowercase(), file.to_string()], g.title.as_ref()).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
        };
        assert_eq!(find(0, "big"), ["Big Game.png"]);
        // the video of the same year, before the picture with the exact name
        assert_eq!(find(1, "big"), ["Big Game (Stern) (1980) (JPSalas) (1.0.2).f4v"]);
        assert_eq!(find(0, "st13"), ["Star Trek (2013).png"]);
        // "Star Trek.png" could be of either Star Trek
        assert!(find(0, "st79").is_empty());
        assert!(find(0, "trek").is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The demo tables and media of a PinballX installation (only read), copied into a folder of the test
    #[test]
    fn real_pinballx() {
        let pbx = Path::new(r"D:\VPin\PinballX");
        let xml = pbx.join(r"Databases\Visual Pinball\Visual Pinball.xml");
        let demo = pbx.join(r"Media\Visual Pinball\Wheel Images\Big Game.png");
        if !xml.exists() || !demo.exists() {
            return;
        }
        let games = scan::read_games(&xml).unwrap();
        let media = scan::scan_media(&pbx.join(r"Media\Visual Pinball")).unwrap();
        let d = temp("real_pinballx");
        std::fs::create_dir_all(d.join("src")).unwrap();
        for (file, medias) in [("16-9 Big Game", 3), ("Road Kings VP9 FS", 3)] {
            let Some(game) = games.get(&file.to_lowercase()) else { continue };
            std::fs::write(d.join("src").join(format!("{file}.vpx")), b"vpx").unwrap();
            let tables = scan::scan_source(&d.join("src")).unwrap();
            let t = tables.iter().find(|t| t.stem == file).unwrap();
            let p = plan::plan(t, file, true, plan::Sources { game: Some(game), media: Some(&media), ..Default::default() }, &plan::Options::default());
            for (_, i) in &p.items {
                eprintln!("  {}  <-  {}", i.rel.display(), i.src.display());
            }
            assert_eq!(p.count(plan::Kind::Media), medias, "{file}");
            let (tx, rx) = copy::spawn(Arc::new(AtomicBool::new(false)), egui::Context::default());
            let files: Vec<(PathBuf, PathBuf)> = p.items.into_iter().map(|(_, i)| (i.src, i.rel)).collect();
            let dest = d.join("dst").join(file);
            tx.send(copy::Job { table: file.into(), dest: dest.clone(), files: files.clone(), aliases: Vec::new(), info: None, overwrite: false }).unwrap();
            assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 4, .. })));
            for (from, to) in files {
                assert_eq!(std::fs::read(from).unwrap(), std::fs::read(dest.join(to)).unwrap());
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn real_collection() {
        // read only: the Popper database and media of the collection on P:
        let db = Path::new(r"P:\PinUPPlayer\PUPDatabase.db");
        let media = Path::new(r"P:\PinUpMedia\SS");
        let pm_dir = Path::new(r"P:\VisualPinball\VPinMame");
        if !db.exists() || !media.exists() {
            return;
        }
        let games = scan::read_games(db).unwrap();
        let g = games.get("250cc (inder 1992)").expect("250cc in Popper");
        assert_eq!(g.rom, "ind250cc");
        let m = scan::scan_media(media).unwrap();
        let pm = scan::scan_pinmame(pm_dir).ok();
        let src = Path::new(r"P:\VisualPinball\Tables\SS");
        let tables = scan::scan_source(src).unwrap();
        let t = tables.iter().find(|t| t.stem == "250cc (Inder 1992)").unwrap();
        let info = script::read_script(&t.vpx).map(|s| script::parse(&s));
        eprintln!("  script: {info:?}");
        let pup = scan::scan_pup(Path::new(r"P:\PinUPPlayer\PUPVideos")).ok();
        let sources = plan::Sources { game: Some(g), script: info.as_ref(), media: Some(&m), pinmame: pm.as_ref(), pup: pup.as_ref(), vpmu: None, studio: None, names: None };
        let p = plan::plan(t, &t.stem, true, sources, &plan::Options::default());
        for (_, i) in &p.items {
            eprintln!("  {}  <-  {}", i.rel.display(), i.src.display());
        }
        eprintln!("  missing: {:?}  (VPinMAME: {})", p.missing, pm.map(|p| p.roms.len()).unwrap_or(0));
        assert!(p.count(plan::Kind::Media) >= 3);
    }

    /// The groups in the real collections (run with --ignored); only read
    #[test]
    #[ignore]
    fn survey_groups() {
        let aliases = scan::scan_pinmame(Path::new(r"P:\VisualPinball\VPinMame")).unwrap().aliases;
        let mut cache = script::Cache::load(config_file().map(|f| f.with_file_name("scripts.tsv")));
        for dir in ["SS", "EM", "Original"] {
            let sources = scan::scan_source(&Path::new(r"P:\VisualPinball\Tables").join(dir)).unwrap();
            let tables: Vec<groups::Table> = sources
                .iter()
                .map(|t| {
                    let (rom, base) = groups::roms(cache.get(&t.vpx).rom.as_deref().unwrap_or_default(), &aliases);
                    groups::Table { name: t.stem.clone(), rom, base }
                })
                .collect();
            let start = std::time::Instant::now();
            let list = groups::find(&tables);
            let sure: Vec<_> = list.iter().filter(|g| g.sure()).collect();
            let unclear = sure.iter().filter(|g| !groups::main_table(&g.tables.iter().filter(|t| t.1).map(|t| tables[t.0].name.as_str()).collect::<Vec<_>>()).1).count();
            println!("{dir}: {} tables, {:?}; sure {} groups with {} tables, {unclear} without a clear main table; {} suggestions", tables.len(), start.elapsed(), sure.len(), sure.iter().map(|g| g.tables.iter().filter(|t| t.1).count()).sum::<usize>(), list.len() - sure.len());
        }
    }

    /// Statistics over the real collection: the ROMs in split and full sets (run with --ignored)
    #[test]
    #[ignore]
    fn survey_split_roms() {
        let start = std::time::Instant::now();
        let pm = scan::scan_pinmame(Path::new(r"P:\VisualPinball\VPinMame")).unwrap();
        eprintln!("  {} ROMs read in {:?}", pm.roms.len(), start.elapsed());
        let games = scan::read_games(Path::new(r"P:\PinUPPlayer\PUPDatabase.db")).unwrap();
        let mut n = 0;
        for t in &scan::scan_source(Path::new(r"P:\VisualPinball\Tables\SS")).unwrap() {
            let Some(rom) = games.get(&t.stem.to_lowercase()).and_then(|g| pm.rom_found(&g.rom)) else { continue };
            if let Some(z) = pm.zips.get(&rom.to_lowercase()) {
                n += 1;
                eprintln!("  {}: {rom}: {:?}{}", t.stem, z.files, if z.missing.is_empty() { String::new() } else { format!("  MISSING {:?}", z.missing) });
            }
        }
        eprintln!("  {n} tables with a split or full set");
    }

    /// Statistics over the real collection: which tables need an alias (run with --ignored)
    #[test]
    #[ignore]
    fn survey_aliases() {
        let tables = scan::scan_source(Path::new(r"P:\VisualPinball\Tables\SS")).unwrap();
        let games = scan::read_games(Path::new(r"P:\PinUPPlayer\PUPDatabase.db")).unwrap();
        let pm = scan::scan_pinmame(Path::new(r"P:\VisualPinball\VPinMame")).unwrap();
        let mut n = 0;
        for t in &tables {
            let info = script::read_script(&t.vpx).map(|s| script::parse(&s));
            let game = games.get(&t.stem.to_lowercase());
            let p = plan::plan(t, &t.stem, true, plan::Sources { game, script: info.as_ref(), pinmame: Some(&pm), ..Default::default() }, &plan::Options::default());
            for (a, r) in &p.aliases {
                n += 1;
                let rom_there = p.items.iter().any(|(_, i)| i.rel.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&format!("{r}.zip"))));
                eprintln!("  {}: {a} -> {r}  frontend {:?}, script {:?}, ROM copied: {rom_there}", t.stem, game.map(|g| &g.rom), info.as_ref().and_then(|i| i.rom.as_ref()));
            }
        }
        eprintln!("  {n} aliases for {} tables", tables.len());
    }

    /// Statistics over the real collection: how many PuP packs are found (run with --ignored)
    #[test]
    #[ignore]
    fn survey_pup() {
        let tables = scan::scan_source(Path::new(r"P:\VisualPinball\Tables\SS")).unwrap();
        let pup = scan::scan_pup(Path::new(r"P:\PinUPPlayer\PUPVideos")).unwrap();
        let (mut named, mut found, mut by_rom, mut locked) = (0, 0, 0, 0);
        let mut not_found = Vec::new();
        for t in tables.iter().step_by(5) {
            let Some(script) = script::read_script(&t.vpx) else {
                locked += 1;
                continue;
            };
            let info = script::parse(&script);
            let hit = info.pup.iter().find(|p| pup.packs.contains_key(&p.to_lowercase()));
            if !info.pup.is_empty() {
                named += 1;
                if hit.is_some() { found += 1 } else { not_found.push(format!("{} {:?}", t.stem, info.pup)) }
            } else if info.rom.as_ref().is_some_and(|r| pup.packs.contains_key(&r.to_lowercase())) {
                by_rom += 1;
            }
        }
        eprintln!("{} Tische: {named} nennen einen PuP-Pack, {found} davon gefunden, {by_rom} über die ROM, {locked} ohne lesbares Script", tables.len() / 5);
        for n in not_found.iter().take(15) {
            eprintln!("  nicht gefunden: {n}");
        }
    }

    /// Which folders beside the tables of the real collection belong to which table (run with --ignored)
    #[test]
    #[ignore]
    fn survey_flexdmd() {
        for cat in ["Original", "EM", "SS", "Example", "Non Pinball"] {
            let tables = scan::scan_source(&Path::new(r"P:\VisualPinball\Tables").join(cat)).unwrap();
            let Some(folders) = tables.first().map(|t| t.folders.clone()) else { continue };
            let mut users: std::collections::BTreeMap<&String, Vec<&str>> = folders.keys().map(|k| (k, Vec::new())).collect();
            let mut absent = Vec::new();
            for t in &tables {
                let info = script::read_script(&t.vpx).map(|s| script::parse(&s)).unwrap_or_default();
                for f in &info.folders {
                    match users.get_mut(f) {
                        Some(u) => u.push(&t.stem),
                        None if f.ends_with(".ultradmd") || f.ends_with(".flexdmd") => absent.push(format!("{}: {f}", t.stem)),
                        None => {}
                    }
                }
            }
            eprintln!("## {cat}: {} Tische, {} Ordner; genannt, aber nicht da: {}", tables.len(), folders.len(), absent.len());
            for (f, u) in users {
                eprintln!("  {f}: {u:?}");
            }
            for a in absent.iter().take(25) {
                eprintln!("  fehlt: {a}");
            }
        }
    }

    /// Which music of the real collection belongs to which table (run with --ignored)
    #[test]
    #[ignore]
    fn survey_music() {
        for cat in ["Original", "EM", "SS", "Example", "Non Pinball"] {
            let tables = scan::scan_source(&Path::new(r"P:\VisualPinball\Tables").join(cat)).unwrap();
            let Some(music) = tables.first().map(|t| t.music.clone()) else { continue };
            let mut users: std::collections::BTreeMap<&String, Vec<&str>> = music.keys().map(|k| (k, Vec::new())).collect();
            let (mut with, mut absent) = (0, Vec::new());
            for t in &tables {
                let info = script::read_script(&t.vpx).map(|s| script::parse(&s)).unwrap_or_default();
                let hits: Vec<&String> = info.music.iter().filter(|m| music.contains_key(*m)).collect();
                with += !hits.is_empty() as usize;
                if let Some(p) = info.plays.filter(|_| hits.is_empty()) {
                    absent.push(format!("{}: {p}", t.stem));
                }
                for h in hits {
                    users.get_mut(h).unwrap().push(&t.stem);
                }
            }
            eprintln!("## {cat}: {} Tische, {with} mit Musik; {} nicht da", tables.len(), absent.len());
            for (f, u) in users.iter().filter(|(_, u)| u.len() != 1) {
                eprintln!("  {f}: {u:?}");
            }
            for a in &absent {
                eprintln!("  fehlt: {a}");
            }
        }
    }
}
