//! The names of the media types in the new layout: medias/(Type) name.ext. The documentation of VPX leaves them open
//! ("any non-empty type name defines a media slot"), so they can be changed, and media that were migrated under other
//! names can be renamed.

use crate::scan::MEDIA;
use std::path::{Path, PathBuf};

/// One name per entry of scan::MEDIA
pub type Names = [String; MEDIA.len()];

/// The names in the settings file
pub const KEYS: [&str; MEDIA.len()] = ["type_wheel", "type_playfield", "type_backglass", "type_dmd", "type_topper", "type_audio", "type_audiolaunch", "type_loading", "type_flyer", "type_logo", "type_help"];

/// The names this program starts with
pub fn standard() -> Names {
    MEDIA.map(|m| m.1.to_string())
}

/// The names in the documentation of VPX 10.9 (docs/FileLayout.md, December 2026), which its own frontend uses
pub const VPX: [&str; MEDIA.len()] = ["Wheel", "Playfield", "Backglass", "ScoreView", "Topper", "Audio", "AudioLaunch", "Loading", "GameInfo", "Logo", "GameHelp"];

/// The start of the file name of a medium
pub fn prefix(name: &str) -> String {
    format!("({}) ", name.trim())
}

/// Why entry 'i' cannot have its name; the flag tells whether that is an error or only worth knowing
pub fn problem(names: &Names, i: usize) -> Option<(bool, String)> {
    let name = names[i].trim();
    let lower = name.to_lowercase();
    if name.is_empty() {
        return Some((true, tr!("a name is needed", "ein Name ist nötig").into()));
    }
    if let Some(c) = name.chars().find(|c| "<>:\"/\\|?*()".contains(*c) || c.is_control()) {
        return Some((true, trf!("\"{c}\" is not allowed", "„{c}“ ist nicht erlaubt")));
    }
    if (0..names.len()).any(|k| k != i && names[k].trim().to_lowercase() == lower) {
        return Some((true, tr!("this name is there twice", "diesen Namen gibt es doppelt").into()));
    }
    // VPX plays types that begin with "Audio" and shows all others
    let sound = MEDIA[i].0.starts_with("Audio");
    if sound != lower.starts_with("audio") {
        return Some((false, if sound { tr!("VPX plays only types that begin with \"Audio\"", "VPX spielt nur Typen ab, die mit „Audio“ beginnen") } else { tr!("VPX takes types that begin with \"Audio\" for sound", "VPX hält Typen, die mit „Audio“ beginnen, für Ton") }.into()));
    }
    None
}

/// What came out of renaming
#[derive(Default, Debug, PartialEq)]
pub struct Renamed {
    pub files: usize,
    /// Files that stay as they are because there is one with the new name already
    pub taken: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// Renames the media in the table folders of 'targets' from the names 'old' to the names 'new'
pub fn rename(targets: &[PathBuf], old: &Names, new: &Names) -> Renamed {
    let changes: Vec<(String, String)> = old.iter().zip(new).filter(|(o, n)| o.trim() != n.trim()).map(|(o, n)| (prefix(o).to_lowercase(), prefix(n))).collect();
    let mut out = Renamed::default();
    for target in targets {
        match std::fs::read_dir(target) {
            Ok(rd) => {
                for folder in rd.flatten().map(|e| e.path().join("medias")).filter(|p| p.is_dir()) {
                    rename_in(&folder, &changes, &mut out);
                }
            }
            Err(e) => out.errors.push(format!("{}: {e}", target.display())),
        }
    }
    out
}

fn rename_in(folder: &Path, changes: &[(String, String)], out: &mut Renamed) {
    let files: Vec<String> = match std::fs::read_dir(folder) {
        Ok(rd) => rd.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
        Err(e) => return out.errors.push(format!("{}: {e}", folder.display())),
    };
    let mut moves: Vec<(String, String)> = files
        .iter()
        .filter_map(|f| {
            let (_, to) = changes.iter().find(|(from, _)| f.to_lowercase().starts_with(from.as_str()))?;
            // the type is what stands before the first ") "
            Some((f.clone(), format!("{to}{}", f.split_once(") ")?.1)))
        })
        .collect();
    // a name that stays taken: also when the file that has it cannot move away itself
    loop {
        let moving: Vec<String> = moves.iter().map(|(f, _)| f.to_lowercase()).collect();
        let before = moves.len();
        moves.retain(|(from, to)| {
            let to = to.to_lowercase();
            let free = moving.contains(&to) || !files.iter().any(|f| f.to_lowercase() == to);
            if !free {
                out.taken.push(folder.join(from));
            }
            free
        });
        if moves.len() == before {
            break;
        }
    }
    // over names in between, as two types can swap their names
    let mut half = Vec::new();
    for (from, to) in moves {
        let between = format!("{from}.renaming");
        match std::fs::rename(folder.join(&from), folder.join(&between)) {
            Ok(()) => half.push((from, between, to)),
            Err(e) => out.errors.push(format!("{}: {e}", folder.join(&from).display())),
        }
    }
    for (from, between, to) in half {
        // if one of them could not move, its name is still taken
        let result = if folder.join(&to).exists() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { std::fs::rename(folder.join(&between), folder.join(&to)) };
        match result {
            Ok(()) => out.files += 1,
            Err(e) => {
                let kept = if folder.join(&from).exists() { &between } else { &from };
                let _ = std::fs::rename(folder.join(&between), folder.join(kept));
                out.errors.push(format!("{}: {e}", folder.join(kept).display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(popper: &str) -> usize {
        MEDIA.iter().position(|m| m.0 == popper).unwrap()
    }

    #[test]
    fn problems() {
        for names in [standard(), VPX.map(String::from)] {
            assert!((0..names.len()).all(|i| problem(&names, i).is_none()), "{names:?}");
        }
        let with = |i: usize, n: &str| {
            let mut names = standard();
            names[i] = n.into();
            problem(&names, i).map(|(bad, _)| bad)
        };
        let help = at("GameHelp");
        for bad in ["", "  ", "a/b", "a)", "wheel ", "A:"] {
            assert_eq!(with(help, bad), Some(true), "{bad}");
        }
        assert_eq!((with(help, "Audio Help"), with(at("Audio"), "Sound"), with(help, "Regel Karte")), (Some(false), Some(false), None));
    }

    #[test]
    fn rename_media() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_names_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = d.join("Table (X 2000)/medias");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(d.join("Empty")).unwrap();
        for f in ["(help) Table (X 2000).png", "(Help) Other.png", "(Flyer) Table (X 2000).jpg", "(Logo) Table (X 2000).png", "(DMD) Table (X 2000).mp4", "(ScoreView) Table (X 2000).mp4", "(Wheel) Table (X 2000).png", "(DMDx) a.png", "notes.txt"] {
            std::fs::write(m.join(f), f).unwrap();
        }
        let old = standard();
        let mut new = VPX.map(String::from);
        // two swap their names, one changes only its case
        (new[at("GameInfo")], new[at("Logo")], new[at("Wheel")]) = ("Logo".into(), "Flyer".into(), "WHEEL".into());
        let r = rename(&[d.clone(), d.join("missing")], &old, &new);
        assert_eq!((r.files, r.errors.len()), (5, 1), "{r:?}");
        // there is one with the new name: both stay
        assert_eq!(r.taken, [m.join("(DMD) Table (X 2000).mp4")]);
        let mut there: Vec<String> = std::fs::read_dir(&m).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        there.sort();
        assert_eq!(there, ["(DMD) Table (X 2000).mp4", "(DMDx) a.png", "(Flyer) Table (X 2000).png", "(GameHelp) Other.png", "(GameHelp) Table (X 2000).png", "(Logo) Table (X 2000).jpg", "(ScoreView) Table (X 2000).mp4", "(WHEEL) Table (X 2000).png", "notes.txt"]);
        assert_eq!(std::fs::read(m.join("(Flyer) Table (X 2000).png")).unwrap(), b"(Logo) Table (X 2000).png");
        assert_eq!(rename(&[d.clone()], &old, &old), Renamed::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
