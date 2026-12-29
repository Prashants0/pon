//! Simplifies Unix style paths and shows them as a folder tree with sizes.

use std::collections::BTreeMap;

/// Resolves `.`, `..` and repeated slashes. `..` at the root of an absolute path is ignored.
fn simplify(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => match parts.last() {
                Some(&last) if last != ".." => {
                    parts.pop();
                }
                _ if absolute => {}
                _ => parts.push(".."),
            },
            name => parts.push(name),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_string(),
        (false, false) => joined,
    }
}

#[derive(Debug)]
enum Node {
    File(u64),
    Folder(BTreeMap<String, Node>),
}

impl Node {
    fn size(&self) -> u64 {
        match self {
            Node::File(size) => *size,
            Node::Folder(children) => children.values().map(Node::size).sum(),
        }
    }

    /// Adds a file below this node; fails when a file stands where a folder is needed, or the reverse.
    fn insert(&mut self, path: &str, size: u64) -> Result<(), String> {
        let Node::Folder(children) = self else {
            return Err(format!("cannot put {path:?} inside a file"));
        };
        match path.split_once('/') {
            Some((folder, rest)) => children
                .entry(folder.to_string())
                .or_insert_with(|| Node::Folder(BTreeMap::new()))
                .insert(rest, size),
            None => match children.entry(path.to_string()).or_insert(Node::File(0)) {
                Node::File(old) => {
                    *old = size;
                    Ok(())
                }
                Node::Folder(_) => Err(format!("{path:?} is already a folder")),
            },
        }
    }

    fn print(&self, prefix: &str) {
        let Node::Folder(children) = self else { return };
        let mut remaining = children.len();
        for (name, child) in children {
            remaining -= 1;
            let (branch, indent) = if remaining == 0 { ("└── ", "    ") } else { ("├── ", "│   ") };
            let slash = if matches!(child, Node::Folder(_)) { "/" } else { "" };
            println!("{prefix}{branch}{name}{slash} ({})", human_size(child.size()));
            child.print(&format!("{prefix}{indent}"));
        }
    }
}

fn human_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    }
}

fn main() {
    let samples = ["/a/./b//c/", "/../x/../y", "../lib/../../src", "a/..", "/", "docs/./img/../a.md"];
    println!("Simplified:");
    for path in samples {
        println!("  {path:<20} -> {}", simplify(path));
    }

    let files = [
        ("/home/ann/notes.txt", 812),
        ("/home/ann/../ann/music/./song.mp3", 4_321_000),
        ("/home//bob/todo.md", 95),
        ("/home/ann/music/live/../intro.mp3", 1_250_400),
        ("/etc/hosts", 220),
        ("/home/bob/../ann/notes.txt", 2_048),
        ("/var/log/../log/system.log", 73_500),
        ("/etc/hosts/extra", 10),
        ("/../etc/ssh/config", 1_536),
    ];

    let mut first_spelling: BTreeMap<String, &str> = BTreeMap::new();
    let mut root = Node::Folder(BTreeMap::new());
    println!("Remarks:");
    for (path, size) in files {
        let clean = simplify(path);
        if let Some(earlier) = first_spelling.get(&clean) {
            println!("  {path} is the same file as {earlier}");
        }
        match root.insert(clean.trim_start_matches('/'), size) {
            Ok(()) => {
                first_spelling.entry(clean).or_insert(path);
            }
            Err(reason) => println!("  skipped {path}: {reason}"),
        }
    }

    println!("/ ({}, {} files)", human_size(root.size()), first_spelling.len());
    root.print("");
}
