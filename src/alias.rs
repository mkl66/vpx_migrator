//! The ROM aliases of a table in its new folder: pinmame/alias.txt. The PinMAME plugin of VPX 10.9 reads it there
//! (lines "alias,rom") and follows an alias only once, so the line names the ROM that really runs.

use std::path::{Path, PathBuf};

/// An alias and the ROM that runs for it
pub type Alias = (String, String);

/// The alias file, relative to the folder of the table
pub fn rel() -> PathBuf {
    Path::new("pinmame").join("alias.txt")
}

/// The text of the alias file of a folder; empty when there is none
fn read(folder: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(folder.join(rel())) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

/// The aliases that the alias file of 'folder' does not have yet. One with another ROM counts as there:
/// it was changed by hand.
pub fn missing(folder: &Path, aliases: &[Alias]) -> Vec<Alias> {
    if aliases.is_empty() {
        return Vec::new();
    }
    // a file that cannot be read is left alone
    let Ok(text) = read(folder) else { return Vec::new() };
    let there = crate::scan::parse_aliases(&text);
    aliases.iter().filter(|(a, _)| !there.contains_key(&a.to_lowercase())).cloned().collect()
}

/// Adds the aliases that are missing in the alias file of 'folder'; its other lines stay as they are.
/// Returns whether something was added.
pub fn write(folder: &Path, aliases: &[Alias]) -> std::io::Result<bool> {
    if aliases.is_empty() {
        return Ok(false);
    }
    let mut text = read(folder)?;
    let new = missing(folder, aliases);
    if new.is_empty() {
        return Ok(false);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for (alias, rom) in new {
        text += &format!("{alias},{rom}\n");
    }
    let file = folder.join(rel());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, text)?;
    Ok(true)
}

/// The missing aliases in words, for the news of a table
pub fn describe(aliases: &[Alias]) -> Vec<String> {
    aliases.iter().map(|(a, r)| trf!("not migrated yet: alias.txt ({a} → {r})", "noch nicht migriert: alias.txt ({a} → {r})")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_file() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_test_aliasfile_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = |a: &str, r: &str| (a.to_string(), r.to_string());
        assert!(!write(&d, &[]).unwrap());
        assert!(!d.exists());
        assert!(write(&d, &[a("DrDude", "dd_p7")]).unwrap());
        let file = d.join(rel());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "DrDude,dd_p7\n");
        // a second table in the folder, and a line changed by hand (without a line end)
        std::fs::write(&file, "# mine\r\ndrdude,dd_l2").unwrap();
        assert_eq!(missing(&d, &[a("DrDude", "dd_p7"), a("afm_113", "afm_113b")]), [a("afm_113", "afm_113b")]);
        assert!(write(&d, &[a("DrDude", "dd_p7"), a("afm_113", "afm_113b")]).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# mine\r\ndrdude,dd_l2\nafm_113,afm_113b\n");
        assert!(!write(&d, &[a("AFM_113", "afm_113b")]).unwrap());
        // not a text file: not touched
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(missing(&d, &[a("x", "y")]).is_empty());
        assert!(write(&d, &[a("x", "y")]).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
