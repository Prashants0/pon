use std::collections::BTreeMap;

// Treat all paths as absolute, with .. at the root staying at the root.
fn normalize(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    parts
}

#[derive(Default)]
struct Folder<'a> {
    folders: BTreeMap<&'a str, Folder<'a>>,
    files: BTreeMap<&'a str, u64>,
    bytes: u64,
}

impl<'a> Folder<'a> {
    fn insert(&mut self, path: &[&'a str], size: u64) -> Option<u64> {
        let (&file, dirs) = path.split_last().expect("expected a file");
        let mut current = self;
        for &dir in dirs {
            current = current.folders.entry(dir).or_default();
        }
        current.files.insert(file, size)
    }

    fn measure(&mut self) -> u64 {
        self.bytes = self.files.values().sum::<u64>()
            + self.folders.values_mut().map(Folder::measure).sum::<u64>();
        self.bytes
    }

    fn show(&self, name: &str, depth: usize) {
        let indent = "  ".repeat(depth);
        println!("{indent}{name}/  {} bytes", self.bytes);
        for (dir, child) in &self.folders {
            child.show(dir, depth + 1);
        }
        for (file, size) in &self.files {
            println!("{indent}  {file}  {size} bytes");
        }
    }
}

fn main() {
    let entries = [
        ("/logs//jan/./a", 180),
        ("/logs/feb/../jan/a", 200),
        ("/logs/feb/b", 350),
        ("/../../notes", 80),
        ("/src/bin/app.rs", 950),
        ("/src/lib.rs", 120),
        ("/src/../notes", 80),
    ];
    let mut root = Folder::default();
    for (raw, size) in entries {
        let path = normalize(raw);
        let status = match root.insert(&path, size) {
            Some(old) if old == size => "duplicate",
            Some(_) => "replaced",
            None => "new",
        };
        println!("{raw} -> /{} ({status})", path.join("/"));
    }
    assert_eq!(root.measure(), 1700);
    root.show("", 0);
}
