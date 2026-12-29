use std::collections::BTreeMap;

fn simplify_path(raw: &str) -> String {
    let is_abs = raw.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if let Some(&top) = stack.last() {
                    if top != ".." {
                        stack.pop();
                    } else if !is_abs {
                        stack.push("..");
                    }
                } else if !is_abs {
                    stack.push("..");
                }
            }
            seg => stack.push(seg),
        }
    }
    if is_abs {
        format!("/{}", stack.join("/"))
    } else if stack.is_empty() {
        ".".to_string()
    } else {
        stack.join("/")
    }
}

#[derive(Default)]
struct DirNode {
    files: BTreeMap<String, u64>,
    dirs: BTreeMap<String, DirNode>,
}

impl DirNode {
    fn insert(&mut self, canonical_path: &str, size: u64) {
        let trimmed = canonical_path.trim_start_matches('/');
        let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
        if let Some((&file, folders)) = parts.split_last() {
            let mut node = self;
            for &dir in folders {
                node = node.dirs.entry(dir.to_string()).or_default();
            }
            *node.files.entry(file.to_string()).or_insert(0) = size;
        }
    }

    fn total_size(&self) -> u64 {
        let file_sum: u64 = self.files.values().sum();
        let dir_sum: u64 = self.dirs.values().map(DirNode::total_size).sum();
        file_sum + dir_sum
    }

    fn print_tree(&self, name: &str, prefix: &str, is_root: bool) {
        if is_root {
            println!("{name} ({} B)", self.total_size());
        }
        let total_children = self.dirs.len() + self.files.len();
        let mut idx = 0;

        for (dir_name, child) in &self.dirs {
            idx += 1;
            let last = idx == total_children;
            let branch = if last { "`-- " } else { "|-- " };
            println!("{prefix}{branch}{dir_name}/ ({} B)", child.total_size());
            let next_prefix = format!("{prefix}{}", if last { "    " } else { "|   " });
            child.print_tree(dir_name, &next_prefix, false);
        }

        for (file_name, size) in &self.files {
            idx += 1;
            let last = idx == total_children;
            let branch = if last { "`-- " } else { "|-- " };
            println!("{prefix}{branch}{file_name} ({size} B)");
        }
    }
}

fn main() {
    let comparisons = [
        ("/proj/src/../src/./main.rs", "/proj/src/main.rs"),
        ("/proj/docs/api/../../README.md", "/proj/README.md"),
        ("/proj/src/lib.rs", "/proj/src/net/mod.rs"),
        ("/../../etc//hosts", "/etc/hosts"),
    ];

    println!("=== Path Simplification & Comparison ===");
    for (a, b) in comparisons {
        let sa = simplify_path(a);
        let sb = simplify_path(b);
        let rel = if sa == sb { "EQUAL" } else { "DIFFER" };
        println!("{rel:<6} | {a} -> {sa}  vs  {sb}");
    }

    let raw_files = [
        ("/app/./src/main.rs", 2_450),
        ("/app/src/net/../net/http.rs", 5_120),
        ("/app/src/net/tls.rs", 3_840),
        ("/app/src/util/./format.rs", 1_620),
        ("/app/assets/icons/../logo.svg", 8_400),
        ("/app/assets/theme.css", 2_100),
        ("/app/docs/guide/../README.md", 1_950),
        ("/app/Cargo.toml", 680),
    ];

    let mut normalized: Vec<(String, u64)> = raw_files
        .iter()
        .map(|(p, sz)| (simplify_path(p), *sz))
        .collect();
    normalized.sort_by(|a, b| a.0.cmp(&b.0));

    let mut root = DirNode::default();
    for (path, size) in &normalized {
        root.insert(path, *size);
    }

    println!("\n=== Folder Tree With Rolled-Up Sizes ===");
    root.print_tree("/", "", true);
}
