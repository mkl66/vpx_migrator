//! The structure of a target folder: its subfolders and files with sizes, for its flyover (only the
//! sums) and its info window (everything, see SUMMED). Read in the background: a PuP pack can hold thousands of files.

use std::path::Path;

struct Node {
    name: String,
    dir: bool,
    /// The size of a file, or of all files in a folder
    size: u64,
    /// The number of files in a folder, with those in its subfolders
    files: usize,
    /// Folders first, then files, each sorted by name
    children: Vec<Node>,
}

/// Folders that get a single line with the number of their files and their size, as they can hold
/// very many files that say little on their own
const SUMMED: [&str; 3] = ["cache", "altsound", "pupvideos"];

/// Reads folder 'path' with everything in it
fn read(path: &Path) -> Node {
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
    /// The size; for a folder of SUMMED with the number of its files
    pub size: String,
    /// The first part of the path below the table folder ("medias", "pinmame", ...), for the color;
    /// empty for a file directly in the table folder
    pub top: String,
    pub dir: bool,
    /// The file is a table (.vpx)
    pub table: bool,
}

/// Everything in a folder, ready to be shown
pub struct Tree {
    pub files: usize,
    pub size: u64,
    pub lines: Vec<Line>,
}

/// Reads folder 'path'; 'size' writes a size
pub fn load(path: &Path, size: impl Fn(u64) -> String) -> Tree {
    let root = read(path);
    Tree { files: root.files, size: root.size, lines: lines(&root, size) }
}

/// One line for each folder and file, without what is in the folders of SUMMED
fn lines(root: &Node, size: impl Fn(u64) -> String) -> Vec<Line> {
    fn walk(n: &Node, depth: usize, top: &str, size: &dyn Fn(u64) -> String, out: &mut Vec<Line>) {
        for c in &n.children {
            let top = if depth == 0 { if c.dir { c.name.clone() } else { String::new() } } else { top.to_string() };
            if c.dir {
                let summed = SUMMED.iter().any(|s| c.name.eq_ignore_ascii_case(s));
                let bytes = if summed { format!("{} · {}", files_text(c.files), size(c.size)) } else { size(c.size) };
                out.push(Line { depth, text: format!("{}{}", c.name, std::path::MAIN_SEPARATOR), size: bytes, top: top.clone(), dir: true, table: false });
                if !summed {
                    walk(c, depth + 1, &top, size, out);
                }
            } else {
                let table = c.name.to_lowercase().ends_with(".vpx");
                out.push(Line { depth, text: c.name.clone(), size: size(c.size), top, dir: false, table });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, "", &size, &mut out);
    out
}

pub fn files_text(n: usize) -> String {
    if n == 1 { tr!("1 file", "1 Datei").to_string() } else { trf!("{n} files", "{n} Dateien") }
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
        std::fs::create_dir_all(t.join("PUPVideos/Pack/sub")).unwrap();
        std::fs::create_dir_all(t.join("music/a/b")).unwrap();
        std::fs::write(t.join("music/a/b/1.mp3"), b"mp3").unwrap();
        std::fs::write(t.join("Table (X 2000).vpx"), vec![0u8; 1000]).unwrap();
        std::fs::write(t.join("Table (X 2000).ini"), b"ini").unwrap();
        std::fs::write(t.join("medias/(Wheel) Table (X 2000).png"), b"png").unwrap();
        for i in 0..5 {
            std::fs::write(t.join(format!("PUPVideos/Pack/sub/{i}.mp4")), b"mp4").unwrap();
        }
        let n = read(&t);
        assert_eq!((n.files, n.size), (9, 1000 + 3 + 3 + 3 + 15));
        // folders first
        assert_eq!(n.children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["medias", "music", "PUPVideos", "Table (X 2000).ini", "Table (X 2000).vpx"]);
        let tree = load(&t, |b| b.to_string());
        assert_eq!((tree.files, tree.size), (9, 1024));
        // every folder and file has its line, however deep, but not those in a PuP pack
        let l = &tree.lines;
        let texts: Vec<&str> = l.iter().map(|l| l.text.as_str()).collect();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(l.len(), 5 + 4, "{texts:?}");
        assert_eq!(texts[0], format!("medias{sep}"));
        assert_eq!(texts[1], "(Wheel) Table (X 2000).png");
        assert_eq!(l[1].top, "medias");
        let last = l.iter().find(|l| l.text == "1.mp3").unwrap();
        assert_eq!((last.depth, last.top.as_str(), last.size.as_str()), (3, "music", "3"));
        let pup = l.iter().find(|l| l.top == "PUPVideos").unwrap();
        assert_eq!((pup.depth, pup.text.as_str()), (0, format!("PUPVideos{sep}").as_str()));
        assert!(pup.size.starts_with("5 ") && pup.size.ends_with(" · 15"), "{}", pup.size);
        assert!(l.iter().any(|l| l.top.is_empty() && !l.dir && !l.table));
        assert!(l.last().unwrap().table);
        let _ = std::fs::remove_dir_all(&d);
    }
}
