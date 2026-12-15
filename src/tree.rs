//! The structure of a target folder for its flyover: its subfolders and files with sizes.
//! Read in the background (a PuP pack can hold thousands of files), shown shortened.

use std::path::Path;

pub struct Node {
    pub name: String,
    pub dir: bool,
    /// The size of a file, or of all files in a folder
    pub size: u64,
    /// The number of files in a folder, with those in its subfolders
    pub files: usize,
    /// Folders first, then files, each sorted by name
    pub children: Vec<Node>,
}

/// Reads folder 'path' with everything in it
pub fn read(path: &Path) -> Node {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut node = Node { name, dir: true, size: 0, files: 0, children: Vec::new() };
    let Ok(rd) = std::fs::read_dir(path) else { return node };
    for e in rd.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            let child = read(&e.path());
            node.size += child.size;
            node.files += child.files;
            node.children.push(child);
        } else {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            node.size += size;
            node.files += 1;
            node.children.push(Node { name: e.file_name().to_string_lossy().into_owned(), dir: false, size, files: 0, children: Vec::new() });
        }
    }
    node.children.sort_by_cached_key(|c| (!c.dir, c.name.to_lowercase()));
    node
}

/// One line of the shown structure
pub struct Line {
    pub depth: usize,
    pub text: String,
    pub size: String,
    /// The first part of the path below the table folder ("medias", "pinmame", ...), for the color;
    /// empty for a file directly in the table folder
    pub top: String,
    pub dir: bool,
    /// The file is a table (.vpx)
    pub table: bool,
}

/// The lines to show: at most 'per_dir' entries of a folder, folders deeper than 'max_depth' only
/// as a summary; 'size' writes a size
pub fn lines(root: &Node, per_dir: usize, max_depth: usize, size: impl Fn(u64) -> String) -> Vec<Line> {
    fn walk(n: &Node, depth: usize, top: &str, per_dir: usize, max_depth: usize, size: &dyn Fn(u64) -> String, out: &mut Vec<Line>) {
        for (i, c) in n.children.iter().enumerate() {
            if i == per_dir {
                let rest = &n.children[i..];
                let (dirs, files) = (rest.iter().filter(|c| c.dir).count(), rest.iter().filter(|c| !c.dir).count());
                let bytes: u64 = rest.iter().map(|c| c.size).sum();
                out.push(Line { depth, text: more(dirs, files), size: size(bytes), top: top.into(), dir: false, table: false });
                break;
            }
            let top = if depth == 0 { if c.dir { c.name.clone() } else { String::new() } } else { top.to_string() };
            if c.dir {
                let summary = if depth + 1 >= max_depth && !c.children.is_empty() { format!("   ({})", files_text(c.files)) } else { String::new() };
                out.push(Line { depth, text: format!("{}{}{summary}", c.name, std::path::MAIN_SEPARATOR), size: size(c.size), top: top.clone(), dir: true, table: false });
                if depth + 1 < max_depth {
                    walk(c, depth + 1, &top, per_dir, max_depth, size, out);
                }
            } else {
                let table = c.name.to_lowercase().ends_with(".vpx");
                out.push(Line { depth, text: c.name.clone(), size: size(c.size), top: top.clone(), dir: false, table });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, "", per_dir, max_depth, &size, &mut out);
    out
}

pub fn files_text(n: usize) -> String {
    if n == 1 { tr!("1 file", "1 Datei").to_string() } else { trf!("{n} files", "{n} Dateien") }
}

fn more(dirs: usize, files: usize) -> String {
    match (dirs, files) {
        (0, f) => trf!("… and {}", "… und {}", files_text(f)),
        (1, 0) => tr!("… and 1 folder", "… und 1 Ordner").to_string(),
        (d, 0) => trf!("… and {d} folders", "… und {d} Ordner"),
        (d, f) => trf!("… and {d} folders, {}", "… und {d} Ordner, {}", files_text(f)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_tree() {
        let d = std::env::temp_dir().join(format!("vpx_migrator_tree_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let t = d.join("Table (X 2000)");
        std::fs::create_dir_all(t.join("medias")).unwrap();
        std::fs::create_dir_all(t.join("pupvideos/Pack/sub")).unwrap();
        std::fs::write(t.join("Table (X 2000).vpx"), vec![0u8; 1000]).unwrap();
        std::fs::write(t.join("Table (X 2000).ini"), b"ini").unwrap();
        std::fs::write(t.join("medias/(Wheel) Table (X 2000).png"), b"png").unwrap();
        for i in 0..5 {
            std::fs::write(t.join(format!("pupvideos/Pack/sub/{i}.mp4")), b"mp4").unwrap();
        }
        let n = read(&t);
        assert_eq!((n.files, n.size), (8, 1000 + 3 + 3 + 15));
        // folders first
        assert_eq!(n.children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["medias", "pupvideos", "Table (X 2000).ini", "Table (X 2000).vpx"]);
        let l = lines(&n, 3, 2, |b| b.to_string());
        let texts: Vec<&str> = l.iter().map(|l| l.text.as_str()).collect();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(texts[0], format!("medias{sep}"));
        assert_eq!(texts[1], "(Wheel) Table (X 2000).png");
        assert_eq!(l[1].top, "medias");
        // the pack is deeper than 2 levels: only its summary
        assert!(texts[3].starts_with(&format!("Pack{sep}")) && texts[3].contains('5'), "{texts:?}");
        // the 4th entry of the table folder: "… 1 more"
        assert!(texts.last().unwrap().starts_with('…'), "{texts:?}");
        assert!(l.iter().any(|l| l.top.is_empty() && !l.dir && !l.table));
        let _ = std::fs::remove_dir_all(&d);
    }
}
