// Paths follow the rules of the system: the same program prints something else on Windows.
use std::collections::hash_map::DefaultHasher;
use std::env;
use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::path::{Component, Path, PathBuf};

const PATHS: [&str; 64] = [
    "", ".", "..", "a", "a.b", ".a", "a.", "a/b", "a\\b", "a/b\\c", "a//b", "a\\\\b", "a/./b", "a\\.\\b", "a/../b", "./a",
    ".\\a", "/", "\\", "/a", "\\a", "//", "\\\\", "//a", "\\\\a", "\\\\a\\", "\\\\a\\b", "\\\\a\\b\\", "\\\\a\\b\\c\\d", "//a/b/c", "\\\\a\\\\b", "/\\a/b\\c",
    "C:", "c:", "C:a", "C:a\\b.c", "C:\\", "C:/", "c:/a", "C:\\a\\b", "C:.\\a", "C:\\.\\a", "C:\\a\\..\\b", "1:\\a",
    "\\\\?\\", "\\\\?\\a", "\\\\?\\a\\b", "\\\\?\\a/b\\c", "\\\\?\\C:", "\\\\?\\C:\\", "\\\\?\\C:/a", "\\\\?\\C:\\a\\.\\b\\..\\c", "\\\\?\\C:a", "\\\\?\\UNC\\a\\b\\c", "\\\\?\\UNC\\a", "\\\\?\\UNC\\",
    "\\\\.\\COM1", "\\\\.\\C:\\a", "//./a/b", "//?/C:/a", "\\\\?/a", "a:b", "a.tar.gz", "ä/ö.ü",
];

fn hash(p: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    p.hash(&mut h);
    h.finish()
}

fn alone(text: &str) {
    let p = Path::new(text);
    println!("{:?} {} {} {}", p, p.is_absolute(), p.is_relative(), p.has_root());
    println!("  {:?} {:?} {:?} {:?}", p.parent(), p.file_name(), p.file_stem(), p.extension());
    for c in p.components() {
        match c {
            Component::Prefix(x) => println!("  {:?} {:?} {:?} {}", c, x.as_os_str(), x.kind(), x.kind().is_verbatim()),
            c => println!("  {:?} {:?}", c, c.as_os_str()),
        }
    }
    let back: Vec<Component> = p.components().rev().collect();
    println!("  {:?}", back);
    let mut both = p.components();
    while let (Some(a), b) = (both.next(), both.next_back()) { println!("  {:?} {:?} {:?}", a, b, both.as_path()); }
    let mut end = p.components();
    while end.next_back().is_some() { print!("  {:?}", end.as_path()); }
    println!();
    println!("  {:?}", p.iter().collect::<Vec<&OsStr>>());
    println!("  {:?}", p.ancestors().collect::<Vec<_>>());
    println!("  {:?} {:?}", p.with_file_name("x.y"), p.with_extension("z"));
    let mut b = p.to_path_buf();
    println!("  {} {:?}", b.pop(), b);
    println!("  {} {:?}", b.set_extension("e"), b);
    let mut b = p.to_path_buf();
    b.set_file_name("n");
    println!("  {:?} {:?}", b, p.components().collect::<PathBuf>());
}

fn main() {
    println!("{:?} {:?}", std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR_STR);
    for c in ['/', '\\', ':', 'a'] { print!("{} ", std::path::is_separator(c)); }
    println!();
    for p in PATHS { alone(p); }
    for a in PATHS {
        for b in PATHS {
            let (p, q) = (Path::new(a), Path::new(b));
            let same = hash(p) == hash(q);
            println!("{:?} {:?} {} {} {:?} {} {} {:?}", p.join(q), p.cmp(q), p == q, same, p.strip_prefix(q).ok(), p.starts_with(q), p.ends_with(q), p.partial_cmp(q));
        }
    }
    for list in ["", "a", "a:b;c", ";a;;b;", "\"a;b\";c", "C:\\a;\"C:\\b;c\"\\d;e\"f", ":a::b"] {
        println!("{:?}", env::split_paths(list).collect::<Vec<_>>());
    }
    for list in [&["a", "b"][..], &["a;b", "c"], &["a:b", "c"], &["a\"b"], &[], &[""]] {
        match env::join_paths(list) { Ok(s) => println!("{:?}", s), Err(e) => println!("{} {:?}", e, e) }
    }
    let here = env::current_dir().unwrap();
    println!("{} {}", here.is_absolute(), here.join("x").strip_prefix(&here).unwrap().display());
    println!("{}", env::current_exe().unwrap().is_absolute());
    println!("{}", env::temp_dir().is_absolute());
    for p in PATHS {
        // What is relative begins with the folder of this program.
        match std::path::absolute(p) {
            Ok(q) => println!("{:?} {:?}", p, q.strip_prefix(&here).map(Path::to_path_buf).unwrap_or(q.clone())),
            Err(e) => println!("{:?} {} {:?}", p, e, e.kind()),
        }
    }
}
