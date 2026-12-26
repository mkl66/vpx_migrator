//! The copy worker: copies the files of one table after the other into a folder, with progress.

use eframe::egui;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct Job {
    /// Name of the table, for the messages
    pub table: String,
    /// The table's folder; created if missing
    pub dest: PathBuf,
    /// Files to copy: from, to (to: relative to 'dest')
    pub files: Vec<(PathBuf, PathBuf)>,
    /// ROM aliases to add to pinmame/alias.txt
    pub aliases: Vec<crate::alias::Alias>,
    /// The .info to write; one that is there is completed, never replaced
    pub info: Option<crate::info::Work>,
    /// Replace files that are already there (else they are skipped)
    pub overwrite: bool,
}

pub enum Event {
    Started { table: String, total: u64 },
    Progress { done: u64, file: String },
    /// copied files, skipped files
    Done { table: String, dest: PathBuf, copied: usize, skipped: usize },
    Failed { table: String, error: String },
    Cancelled { table: String },
}

/// Starts the worker thread. Jobs sent to it are done in order.
pub fn spawn(cancel: Arc<AtomicBool>, ctx: egui::Context) -> (Sender<Job>, Receiver<Event>) {
    let (job_tx, job_rx) = channel::<Job>();
    let (ev_tx, ev_rx) = channel::<Event>();
    std::thread::spawn(move || {
        let send = |e: Event| {
            let _ = ev_tx.send(e);
            ctx.request_repaint();
        };
        while let Ok(job) = job_rx.recv() {
            run(job, &cancel, &send);
            if cancel.load(Ordering::Relaxed) {
                // also drop the jobs waiting behind it
                while let Ok(j) = job_rx.try_recv() {
                    send(Event::Cancelled { table: j.table });
                }
                cancel.store(false, Ordering::Relaxed);
            }
        }
    });
    (job_tx, ev_rx)
}

fn run(job: Job, cancel: &AtomicBool, send: &dyn Fn(Event)) {
    // folders (AltSound, AltColor, PuP packs) are copied file by file
    let files = crate::plan::expand(&job.files);
    let total = files.iter().filter_map(|(f, _)| f.metadata().ok()).map(|m| m.len()).sum();
    send(Event::Started { table: job.table.clone(), total });
    let created = !job.dest.exists();
    if let Err(e) = std::fs::create_dir_all(&job.dest) {
        send(Event::Failed { table: job.table, error: format!("{}: {e}", job.dest.display()) });
        return;
    }
    let (mut copied, mut skipped, mut done) = (0, 0, 0u64);
    for (src, rel) in &files {
        let name = rel.file_name().unwrap_or_default();
        let dst = job.dest.join(rel);
        if dst.exists() && !job.overwrite {
            skipped += 1;
            done += src.metadata().map(|m| m.len()).unwrap_or(0);
            continue;
        }
        if let Some(parent) = dst.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                send(Event::Failed { table: job.table, error: format!("{}: {e}", parent.display()) });
                return;
            }
        }
        match copy_file(src, &dst, cancel, &mut done, &|done| send(Event::Progress { done, file: name.to_string_lossy().into_owned() })) {
            Ok(true) => copied += 1,
            Ok(false) => {
                // cancelled: the empty folders made for this table go again
                if created {
                    remove_empty(&job.dest);
                }
                send(Event::Cancelled { table: job.table });
                return;
            }
            Err(e) => {
                send(Event::Failed { table: job.table, error: format!("{}: {e}", src.display()) });
                return;
            }
        }
    }
    match crate::alias::write(&job.dest, &job.aliases) {
        Ok(true) => copied += 1,
        Ok(false) => {}
        Err(e) => {
            send(Event::Failed { table: job.table, error: format!("{}: {e}", job.dest.join(crate::alias::rel()).display()) });
            return;
        }
    }
    if let Some(info) = &job.info {
        match info.write(&job.dest) {
            Ok(true) => copied += 1,
            Ok(false) => {}
            Err(e) => {
                send(Event::Failed { table: job.table, error: format!("{}: {e}", job.dest.join(&info.rel).display()) });
                return;
            }
        }
    }
    send(Event::Done { table: job.table, dest: job.dest, copied, skipped });
}

/// Copies through a temporary file, which only replaces 'dst' once complete. Keeps the modification time.
/// Returns false if cancelled.
fn copy_file(src: &Path, dst: &Path, cancel: &AtomicBool, done: &mut u64, progress: &dyn Fn(u64)) -> std::io::Result<bool> {
    let mut tmp_name = dst.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".migrating");
    let tmp = dst.with_file_name(tmp_name);
    let result = (|| {
        let mut input = std::fs::File::open(src)?;
        let modified = input.metadata()?.modified().ok();
        let mut output = std::fs::File::create(&tmp)?;
        let mut buf = vec![0u8; 4 << 20];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n])?;
            *done += n as u64;
            progress(*done);
        }
        output.flush()?;
        if let Some(m) = modified {
            let _ = output.set_modified(m);
        }
        drop(output);
        if dst.exists() {
            std::fs::remove_file(dst)?;
        }
        std::fs::rename(&tmp, dst)?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Removes 'dir' and its subfolders if there are no files in them
fn remove_empty(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty(&e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}
