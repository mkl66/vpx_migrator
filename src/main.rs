//! VPX Migrator: brings a VPX 10.8 table collection (all tables in one folder, organized with
//! PinUP Popper) into the VPX 10.9 layout with one folder per table.
//!
//! Top: the configuration (source folder, target folder, VPX exe, Popper database), remembered.
//! Bottom: the tables of the source folder and the folders of the target folder.
//! Dragging a table onto "Neuer Folder" makes a folder of the table's name and copies the table
//! (the .vpx and the files of the same name beside it) into it; dragging it onto an existing
//! folder copies it into that folder.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod copy;
mod scan;
mod theme;

use eframe::egui::{self, Color32, Id, RichText, Sense, Vec2};
use scan::{PopperGame, SourceTable, Target, TargetFolder};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// What is dragged: the index of a source table
struct DragTable(usize);

enum ScanMsg {
    Source(u64, Result<Vec<SourceTable>, String>),
    Target(u64, Result<Target, String>),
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
}

struct App {
    // configuration
    source: String,
    target: String,
    vpx_exe: String,
    popper_db: String,
    saved_config: String,
    // source folder
    sources: Vec<SourceTable>,
    source_for: String,
    source_gen: u64,
    source_scanning: bool,
    source_err: Option<String>,
    filter_src: String,
    // target folder
    target_data: Option<Target>,
    target_for: String,
    target_gen: u64,
    target_scanning: bool,
    target_err: Option<String>,
    filter_tgt: String,
    // Popper
    popper: HashMap<String, PopperGame>,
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
    pending: Option<Pending>,
    log: Vec<(Color32, String)>,
    logo: Option<egui::TextureHandle>,
}

fn config_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|b| PathBuf::from(b).join("vpx_migrator").join("gui.ini"))
}

/// Size in German notation
fn size(bytes: u64) -> String {
    let b = bytes as f64;
    let text = if b >= 1073741824.0 {
        format!("{:.2} GB", b / 1073741824.0)
    } else if b >= 1048576.0 {
        format!("{:.1} MB", b / 1048576.0)
    } else {
        format!("{:.0} KB", b / 1024.0)
    };
    text.replace('.', ",")
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let (scan_tx, scan_rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (job_tx, ev_rx) = copy::spawn(cancel.clone(), ctx.clone());
        let mut app = Self {
            source: String::new(),
            target: String::new(),
            vpx_exe: String::new(),
            popper_db: String::new(),
            saved_config: String::new(),
            sources: Vec::new(),
            source_for: String::new(),
            source_gen: 0,
            source_scanning: false,
            source_err: None,
            filter_src: String::new(),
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
            pending: None,
            log: Vec::new(),
            logo: None,
        };
        if let Some(text) = config_file().and_then(|f| std::fs::read_to_string(f).ok()) {
            for line in text.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                match k {
                    "source" => app.source = v.into(),
                    "target" => app.target = v.into(),
                    "vpx_exe" => app.vpx_exe = v.into(),
                    "popper_db" => app.popper_db = v.into(),
                    _ => {}
                }
            }
        }
        app.saved_config = app.config_text();
        app
    }

    fn config_text(&self) -> String {
        format!("source={}\ntarget={}\nvpx_exe={}\npopper_db={}\n", self.source.trim(), self.target.trim(), self.vpx_exe.trim(), self.popper_db.trim())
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
        self.target_gen += 1;
        self.target_scanning = true;
        let (generation, dir, tx) = (self.target_gen, PathBuf::from(self.target.trim()), self.scan_tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ScanMsg::Target(generation, scan::scan_target(&dir)));
        });
    }

    /// Starts reading a folder whose path has changed, and the Popper database
    fn follow_paths(&mut self) {
        let s = self.source.trim().to_string();
        if s != self.source_for {
            self.source_for = s.clone();
            self.sources.clear();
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
            self.target_err = None;
            self.target_scanning = false;
            self.target_gen += 1;
            if Path::new(&t).is_dir() {
                self.scan_target();
            }
        }
        let db = self.popper_db.trim().to_string();
        if db != self.popper_for {
            self.popper_for = db.clone();
            self.popper.clear();
            self.popper_err = None;
            if Path::new(&db).is_file() {
                match scan::read_popper(Path::new(&db)) {
                    Ok(games) => self.popper = games,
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
                        Ok(t) => self.sources = t,
                        Err(e) => self.source_err = Some(e),
                    }
                }
                ScanMsg::Target(g, r) if g == self.target_gen => {
                    self.target_scanning = false;
                    match r {
                        Ok(t) => self.target_data = Some(t),
                        Err(e) => self.target_err = Some(e),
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
                    let mut text = format!("✔ {table}  →  {folder}   ({copied} Datei{} kopiert", if copied == 1 { "" } else { "en" });
                    if skipped > 0 {
                        text += &format!(", {skipped} übersprungen");
                    }
                    text.push(')');
                    self.msg(theme::GREEN, text);
                    self.note_copied(&dest);
                }
                copy::Event::Failed { table, error } => {
                    self.finish_job();
                    self.msg(theme::RED, format!("✖ {table}: {error}"));
                }
                copy::Event::Cancelled { table } => {
                    self.finish_job();
                    self.msg(theme::ORANGE, format!("Abgebrochen: {table}"));
                }
            }
        }
    }

    fn finish_job(&mut self) {
        self.busy = None;
        self.outstanding = self.outstanding.saturating_sub(1);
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
            target.vpx_names.insert(t.to_lowercase());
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

    // ---------- copying ----------

    /// A table was dropped: onto "Neuer Folder" (dest = None) or onto a folder
    fn request_copy(&mut self, index: usize, dest: Option<PathBuf>) {
        let Some(t) = self.sources.get(index) else { return };
        let dest = dest.unwrap_or_else(|| Path::new(self.target.trim()).join(scan::folder_name(&t.stem)));
        let files = t.files();
        let conflicts: Vec<String> = files.iter().filter_map(|f| f.file_name()).filter(|n| dest.join(n).exists()).map(|n| n.to_string_lossy().into_owned()).collect();
        let job = copy::Job { table: t.stem.clone(), files, dest, overwrite: false };
        if conflicts.is_empty() {
            self.send_job(job);
        } else {
            self.pending = Some(Pending { job, conflicts });
        }
    }

    fn send_job(&mut self, job: copy::Job) {
        let folder = job.dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (table, is_new) = (job.table.clone(), !job.dest.exists());
        if self.job_tx.send(job).is_ok() {
            self.outstanding += 1;
            let what = if is_new { "neuer Folder" } else { "Folder" };
            self.msg(theme::CYAN, format!("{table}  →  {what} '{folder}'"));
        } else {
            self.msg(theme::RED, "Der Kopier-Vorgang läuft nicht mehr – bitte das Programm neu starten.");
        }
    }

    fn conflict_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.pending else { return };
        let mut choice = None;
        let folder = p.job.dest.display().to_string();
        egui::Modal::new(Id::unique("conflict")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            theme::heading(ui, "Dateien schon vorhanden", theme::ORANGE);
            ui.label(RichText::new(format!("In {folder} gibt es schon:")).color(theme::TEXT));
            for c in &p.conflicts {
                ui.label(RichText::new(format!("  • {c}")).color(theme::YELLOW));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::button(ui, true, "Überschreiben") {
                    choice = Some(Some(true));
                }
                if p.conflicts.len() < p.job.files.len() && theme::button(ui, true, "Nur fehlende kopieren") {
                    choice = Some(Some(false));
                }
                if theme::button(ui, true, "Abbrechen") {
                    choice = Some(None);
                }
            });
        });
        if let Some(c) = choice {
            let mut p = self.pending.take().expect("pending");
            match c {
                Some(overwrite) => {
                    p.job.overwrite = overwrite;
                    self.send_job(p.job);
                }
                None => self.msg(theme::GRAY, format!("Nicht kopiert: {}", p.job.table)),
            }
        }
    }

    // ---------- the parts of the window ----------

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let logo = self.logo.get_or_insert_with(|| {
                let (w, h, data) = theme::logo_rgba();
                let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
                ui.ctx().load_texture("logo", image, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)))
            });
            ui.image((logo.id(), egui::vec2(56.0, 56.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                theme::title(ui, "VPX Migrator");
                ui.label(RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION"), "   ·   VPX 10.8 (Popper)  →  VPX 10.9, ein Ordner pro Tisch")).size(11.0).color(theme::GRAY));
            });
        });
        theme::rainbow_line(ui);
    }

    fn config(&mut self, ui: &mut egui::Ui) {
        let src_status = if self.source.trim().is_empty() {
            (theme::GRAY, String::new())
        } else if let Some(e) = &self.source_err {
            (theme::RED, format!("✖ {e}"))
        } else if !Path::new(self.source.trim()).is_dir() {
            (theme::RED, "✖ Ordner nicht gefunden".into())
        } else if self.source_scanning {
            (theme::YELLOW, "lese ...".into())
        } else {
            (theme::GREEN, format!("✔ {} Tische", self.sources.len()))
        };
        let tgt_status = if self.target.trim().is_empty() {
            (theme::GRAY, String::new())
        } else if let Some(e) = &self.target_err {
            (theme::RED, format!("✖ {e}"))
        } else if !Path::new(self.target.trim()).is_dir() {
            (theme::RED, "✖ Ordner nicht gefunden".into())
        } else if let Some(t) = self.target_data.as_ref().filter(|_| !self.target_scanning) {
            (theme::GREEN, format!("✔ {} Folder", t.folders.len()))
        } else {
            (theme::YELLOW, "lese ...".into())
        };
        let exe = self.vpx_exe.trim();
        let exe_status = if exe.is_empty() {
            (theme::GRAY, String::new())
        } else if Path::new(exe).is_file() && exe.to_lowercase().ends_with(".exe") {
            (theme::GREEN, "✔ gefunden".into())
        } else {
            (theme::RED, "✖ keine .exe gefunden".into())
        };
        let db_status = if self.popper_db.trim().is_empty() {
            (theme::GRAY, String::new())
        } else if let Some(e) = &self.popper_err {
            (theme::RED, format!("✖ {e}"))
        } else if !Path::new(self.popper_db.trim()).is_file() {
            (theme::RED, "✖ Datei nicht gefunden".into())
        } else {
            (theme::GREEN, format!("✔ {} Spiele", self.popper.len()))
        };

        theme::card(ui, theme::CYAN, |ui| {
            let edit_width = (ui.available_width() - 420.0).max(200.0);
            egui::Grid::new("config").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                let rows: [(&str, &mut String, Kind, (Color32, String)); 4] = [
                    ("Source-Table-Folder:", &mut self.source, Kind::Folder, src_status),
                    ("Target-Table-Folder:", &mut self.target, Kind::Folder, tgt_status),
                    ("VPX Exe:", &mut self.vpx_exe, Kind::Exe, exe_status),
                    ("PinUP Popper Datenbank:", &mut self.popper_db, Kind::Database, db_status),
                ];
                for (label, value, kind, (color, status)) in rows {
                    ui.label(RichText::new(label).strong().color(theme::YELLOW));
                    ui.add(egui::TextEdit::singleline(value).desired_width(edit_width));
                    if theme::button(ui, true, "Wählen ...") {
                        if let Some(p) = pick(kind, value) {
                            *value = p;
                        }
                    }
                    ui.add(egui::Label::new(RichText::new(status).color(color)).truncate());
                    ui.end_row();
                }
            });
        });
    }

    fn source_list(&mut self, ui: &mut egui::Ui) {
        let dragging = egui::DragAndDrop::payload::<DragTable>(ui.ctx()).map(|d| d.0);
        theme::card(ui, theme::PINK, |ui| {
            ui.horizontal(|ui| {
                theme::heading(ui, "Quell-Tische", theme::PINK);
                ui.label(RichText::new(format!("{}", self.sources.len())).color(theme::GRAY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, Path::new(self.source.trim()).is_dir(), "↻") {
                        self.scan_source();
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.filter_src).hint_text("Filter ...").desired_width(180.0));
                });
            });
            ui.label(RichText::new("Tisch auf „Neuer Folder“ oder auf einen bestehenden Folder ziehen.   ✔ = schon im Ziel").size(11.0).color(theme::GRAY));
            let filter = self.filter_src.trim().to_lowercase();
            let shown: Vec<usize> = (0..self.sources.len())
                .filter(|&i| {
                    if filter.is_empty() {
                        return true;
                    }
                    let t = &self.sources[i];
                    let p = self.popper.get(&t.stem.to_lowercase());
                    t.stem.to_lowercase().contains(&filter) || p.is_some_and(|p| p.display.to_lowercase().contains(&filter) || p.rom.to_lowercase().contains(&filter))
                })
                .collect();
            let migrated = self.target_data.as_ref().map(|t| &t.vpx_names);
            let row_h = 22.0;
            egui::ScrollArea::vertical().id_salt("sources").auto_shrink([false, false]).show_rows(ui, row_h, shown.len(), |ui, range| {
                for &i in &shown[range] {
                    let t = &self.sources[i];
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
                    let resp = ui.interact(rect, Id::unique(("src", i)), Sense::drag());
                    resp.dnd_set_drag_payload(DragTable(i));
                    let name = t.vpx.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let done = migrated.is_some_and(|m| m.contains(&name));
                    let game = self.popper.get(&t.stem.to_lowercase());
                    let painter = ui.painter_at(rect);
                    if dragging == Some(i) {
                        painter.rect_filled(rect, 5.0, theme::PINK.gamma_multiply(0.3));
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 5.0, Color32::from_rgb(0x12, 0x35, 0x26));
                    }
                    let font = egui::FontId::proportional(14.0);
                    let small = egui::FontId::proportional(12.0);
                    let y = rect.center().y;
                    let (mark, mark_color) = if done { ("✔", theme::GREEN) } else { ("•", theme::GRAY) };
                    painter.text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, mark, font.clone(), mark_color);
                    // right side: size, the other files, the ROM
                    let mut x = rect.right() - 6.0;
                    let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, size(t.size), small.clone(), theme::GRAY);
                    x = r.left() - 12.0;
                    let comp = t.companion_text();
                    if !comp.is_empty() {
                        let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, comp, small.clone(), theme::TEAL);
                        x = r.left() - 12.0;
                    }
                    if let Some(g) = game.filter(|g| !g.rom.is_empty()) {
                        let r = painter.text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, &g.rom, small.clone(), theme::CYAN);
                        x = r.left() - 12.0;
                    }
                    let clip = egui::Rect::from_min_max(rect.min, egui::pos2(x.max(rect.left() + 40.0), rect.max.y));
                    let color = if done { theme::GREEN } else { Color32::WHITE };
                    ui.painter_at(clip).text(egui::pos2(rect.left() + 24.0, y), egui::Align2::LEFT_CENTER, &t.stem, font, color);
                    resp.on_hover_ui(|ui| {
                        ui.label(RichText::new(&t.stem).strong().color(Color32::WHITE));
                        match game {
                            Some(g) => {
                                ui.label(RichText::new(format!("Popper: {}", g.display)).color(theme::CYAN));
                                if !g.rom.is_empty() {
                                    ui.label(RichText::new(format!("ROM: {}", g.rom)).color(theme::CYAN));
                                }
                            }
                            None if !self.popper.is_empty() => {
                                ui.label(RichText::new("nicht in der Popper-Datenbank").color(theme::ORANGE));
                            }
                            None => {}
                        }
                        ui.label(RichText::new("Wird kopiert:").color(theme::GRAY));
                        for f in t.files() {
                            ui.label(RichText::new(format!("  {}", f.file_name().unwrap_or_default().to_string_lossy())).color(theme::TEXT));
                        }
                    });
                }
            });
        });
    }

    fn target_list(&mut self, ui: &mut egui::Ui) {
        let dragging = egui::DragAndDrop::payload::<DragTable>(ui.ctx()).map(|d| d.0);
        let target_ok = Path::new(self.target.trim()).is_dir();
        let mut drop: Option<(usize, Option<PathBuf>)> = None;
        theme::card(ui, theme::ORANGE, |ui| {
            ui.horizontal(|ui| {
                theme::heading(ui, "Ziel-Folder", theme::ORANGE);
                let n = self.target_data.as_ref().map_or(0, |t| t.folders.len());
                ui.label(RichText::new(format!("{n}")).color(theme::GRAY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, target_ok, "↻") {
                        self.scan_target();
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.filter_tgt).hint_text("Filter ...").desired_width(180.0));
                });
            });

            // the drop zone for a new folder
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
            let hover = target_ok && resp.dnd_hover_payload::<DragTable>().is_some();
            let painter = ui.painter();
            let (fill, stroke) = if hover {
                (theme::PINK.gamma_multiply(0.35), egui::Stroke::new(2.0, theme::PINK))
            } else if dragging.is_some() && target_ok {
                (Color32::from_rgb(0x12, 0x35, 0x26), egui::Stroke::new(2.0, theme::BUTTON))
            } else {
                (Color32::from_rgb(0x0b, 0x1d, 0x15), egui::Stroke::new(1.0, theme::BUTTON.gamma_multiply(0.6)))
            };
            painter.rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
            painter.text(rect.center() - Vec2::new(0.0, 9.0), egui::Align2::CENTER_CENTER, "+  Neuer Folder", egui::FontId::proportional(18.0), if target_ok { theme::BUTTON } else { theme::GRAY });
            let sub = match (target_ok, dragging.and_then(|i| self.sources.get(i))) {
                (false, _) => "zuerst einen Target-Table-Folder wählen".to_string(),
                (true, Some(t)) if hover => {
                    let name = scan::folder_name(&t.stem);
                    if Path::new(self.target.trim()).join(&name).exists() {
                        format!("„{name}“ gibt es schon – der Tisch wird hineinkopiert")
                    } else {
                        format!("erzeugt „{name}“")
                    }
                }
                (true, _) => "Quell-Tisch hierher ziehen".to_string(),
            };
            painter.text(rect.center() + Vec2::new(0.0, 12.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(12.0), theme::GRAY);
            if target_ok {
                if let Some(d) = resp.dnd_release_payload::<DragTable>() {
                    drop = Some((d.0, None));
                }
            }
            ui.add_space(4.0);

            let Some(target) = &self.target_data else {
                if self.target_scanning {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("lese Ziel-Folder ...").color(theme::YELLOW));
                    });
                }
                return;
            };
            let filter = self.filter_tgt.trim().to_lowercase();
            let shown: Vec<&TargetFolder> = target.folders.iter().filter(|f| filter.is_empty() || f.name.to_lowercase().contains(&filter)).collect();
            let row_h = 22.0;
            egui::ScrollArea::vertical().id_salt("targets").auto_shrink([false, false]).show_rows(ui, row_h, shown.len(), |ui, range| {
                for f in &shown[range] {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
                    let hover = resp.dnd_hover_payload::<DragTable>().is_some();
                    let painter = ui.painter_at(rect);
                    if hover {
                        painter.rect(rect, 5.0, theme::PINK.gamma_multiply(0.35), egui::Stroke::new(1.5, theme::PINK), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 5.0, Color32::from_rgb(0x12, 0x35, 0x26));
                    }
                    let y = rect.center().y;
                    let small = egui::FontId::proportional(12.0);
                    let (count, count_color) = match f.tables.len() {
                        0 => ("leer".to_string(), theme::ORANGE),
                        1 => ("1 VPX".to_string(), theme::GRAY),
                        n => (format!("{n} VPX"), theme::YELLOW),
                    };
                    let r = painter.text(egui::pos2(rect.right() - 6.0, y), egui::Align2::RIGHT_CENTER, count, small, count_color);
                    painter.text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, "▸", egui::FontId::proportional(14.0), theme::ORANGE);
                    let clip = egui::Rect::from_min_max(rect.min, egui::pos2(r.left() - 10.0, rect.max.y));
                    ui.painter_at(clip).text(egui::pos2(rect.left() + 22.0, y), egui::Align2::LEFT_CENTER, &f.name, egui::FontId::proportional(14.0), Color32::WHITE);
                    if let Some(d) = resp.dnd_release_payload::<DragTable>() {
                        drop = Some((d.0, Some(f.path.clone())));
                    }
                    if dragging.is_none() {
                        resp.on_hover_ui(|ui| {
                            ui.label(RichText::new(f.path.display().to_string()).color(theme::GRAY));
                            for t in &f.tables {
                                ui.label(RichText::new(t).color(Color32::WHITE));
                            }
                        });
                    }
                }
            });
        });
        if let Some((i, dest)) = drop {
            self.request_copy(i, dest);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(b) = &self.busy {
                if theme::action_button(ui, true, "Abbrechen") {
                    self.cancel.store(true, Ordering::Relaxed);
                }
                let waiting = self.outstanding.saturating_sub(1);
                if waiting > 0 {
                    ui.label(RichText::new(format!("+{waiting} warten")).color(theme::YELLOW));
                }
                let fraction = if b.total > 0 { b.done as f32 / b.total as f32 } else { 0.0 };
                let text = format!("{}   {}   {} / {}", b.table, b.file, size(b.done), size(b.total));
                ui.add(egui::ProgressBar::new(fraction).fill(theme::TEAL).text(RichText::new(text).strong().color(Color32::BLACK)));
            } else if self.outstanding > 0 {
                ui.spinner();
            } else {
                ui.label(RichText::new("Bereit").color(theme::GRAY));
                if !self.log.is_empty() && theme::button(ui, true, "Protokoll leeren") {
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
        let Some(d) = egui::DragAndDrop::payload::<DragTable>(ctx) else { return };
        let Some(t) = self.sources.get(d.0) else { return };
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("drag_label")));
        let galley = painter.layout_no_wrap(t.stem.clone(), egui::FontId::proportional(14.0), Color32::WHITE);
        let rect = egui::Rect::from_min_size(pos + Vec2::new(14.0, 6.0), galley.size()).expand2(Vec2::new(10.0, 5.0));
        painter.rect(rect, 8.0, Color32::from_rgb(0x2a, 0x08, 0x1a), egui::Stroke::new(1.5, theme::PINK), egui::StrokeKind::Outside);
        painter.galley(rect.min + Vec2::new(10.0, 5.0), galley, Color32::WHITE);
    }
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
        Kind::Exe => dialog.add_filter("Programm", &["exe"]).pick_file(),
        Kind::Database => dialog.add_filter("Popper-Datenbank", &["db"]).add_filter("Alle Dateien", &["*"]).pick_file(),
    };
    picked.map(|p| p.display().to_string())
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.follow_paths();
        self.poll();
        if self.busy.is_some() || self.source_scanning || self.target_scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        egui::Panel::top("top").show(root, |ui| {
            ui.add_space(4.0);
            self.header(ui);
            ui.add_space(4.0);
            self.config(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(root, |ui| self.status_bar(ui));
        egui::CentralPanel::default().show(root, |ui| {
            ui.columns(2, |cols| {
                self.source_list(&mut cols[0]);
                self.target_list(&mut cols[1]);
            });
        });
        self.conflict_dialog(&ctx);
        self.drag_label(&ctx);
        self.save_config();
    }
}

fn main() -> eframe::Result {
    let (width, height, rgba) = theme::logo_rgba();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_icon(egui::IconData { rgba, width, height }).with_inner_size([1200.0, 820.0]).with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VPX Migrator",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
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
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("dst").join("Bestehend")).unwrap();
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

    #[test]
    fn scan_and_copy() {
        let d = temp("copy");
        let src = d.join("src");
        std::fs::write(src.join("Dr. Dude (Bally 1990).vpx"), vec![7u8; 9_000_000]).unwrap();
        std::fs::write(src.join("Dr. Dude (Bally 1990).directb2s"), "b2s").unwrap();
        std::fs::write(src.join("Dr. Dude (Bally 1990).INI"), "ini").unwrap();
        std::fs::write(src.join("Other (X 2000).vpx"), "vpx").unwrap();
        std::fs::write(src.join("readme.txt"), "x").unwrap();
        let tables = scan::scan_source(&src).unwrap();
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0].stem, "Dr. Dude (Bally 1990)");
        assert_eq!(tables[0].companion_text(), "directb2s ini");
        assert_eq!(tables[0].size, 9_000_006);

        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = copy::spawn(cancel.clone(), egui::Context::default());
        let dest = d.join("dst").join(scan::folder_name(&tables[0].stem));
        tx.send(copy::Job { table: tables[0].stem.clone(), files: tables[0].files(), dest: dest.clone(), overwrite: false }).unwrap();
        let ev = wait(&rx);
        assert!(matches!(ev.last(), Some(copy::Event::Done { copied: 3, skipped: 0, .. })));
        assert_eq!(std::fs::metadata(dest.join("Dr. Dude (Bally 1990).vpx")).unwrap().len(), 9_000_000);
        let m_src = std::fs::metadata(src.join("Dr. Dude (Bally 1990).vpx")).unwrap().modified().unwrap();
        let m_dst = std::fs::metadata(dest.join("Dr. Dude (Bally 1990).vpx")).unwrap().modified().unwrap();
        assert_eq!(m_src, m_dst);
        assert!(!std::fs::read_dir(&dest).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".migrating")));

        // again without overwrite: all skipped; into an existing folder
        tx.send(copy::Job { table: "x".into(), files: tables[0].files(), dest: dest.clone(), overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 0, skipped: 3, .. })));
        let existing = d.join("dst").join("Bestehend");
        tx.send(copy::Job { table: "y".into(), files: tables[1].files(), dest: existing.clone(), overwrite: true }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Done { copied: 1, .. })));

        let target = scan::scan_target(&d.join("dst")).unwrap();
        assert_eq!(target.folders.len(), 2);
        assert!(target.vpx_names.contains("dr. dude (bally 1990).vpx"));
        assert!(target.vpx_names.contains("other (x 2000).vpx"));

        // cancel: the half-copied file and the new empty folder are removed
        let dest2 = d.join("dst").join("Cancelled");
        cancel.store(true, Ordering::Relaxed);
        tx.send(copy::Job { table: "c".into(), files: tables[0].files(), dest: dest2.clone(), overwrite: false }).unwrap();
        assert!(matches!(wait(&rx).last(), Some(copy::Event::Cancelled { .. })));
        assert!(!dest2.exists());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!cancel.load(Ordering::Relaxed), "flag is reset after a cancel");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_names() {
        assert_eq!(scan::folder_name("Dr. Dude (Bally 1990)"), "Dr. Dude (Bally 1990)");
        assert_eq!(scan::folder_name("What? A: Table..."), "What_ A_ Table");
    }

    #[test]
    fn popper_db() {
        let db = Path::new(r"P:\PinUPPlayer\PUPDatabase.db");
        if !db.exists() {
            return;
        }
        let games = scan::read_popper(db).unwrap();
        let g = games.get("250cc (inder 1992)").expect("250cc in Popper");
        assert_eq!(g.rom, "ind250cc");
        eprintln!("{} games", games.len());
    }
}
