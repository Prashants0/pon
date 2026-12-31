//! Builds a directory tree in the temp folder, then walks it like `du` and `find`:
//! sizes per folder, largest files, duplicate files, and a cleanup.
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
struct FileInfo {
    path: PathBuf,
    size: u64,
    extension: Option<String>,
    depth: usize,
}

#[derive(Debug, Default)]
struct Walk {
    files: Vec<FileInfo>,
    dir_sizes: BTreeMap<PathBuf, u64>,
    dirs: usize,
    empty_dirs: Vec<PathBuf>,
}

fn walk(root: &Path) -> io::Result<Walk> {
    fn visit(dir: &Path, root: &Path, depth: usize, out: &mut Walk) -> io::Result<u64> {
        let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        let mut total = 0;
        if entries.is_empty() {
            out.empty_dirs.push(dir.strip_prefix(root).unwrap().to_path_buf());
        }
        for entry in entries {
            let path = entry.path();
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                out.dirs += 1;
                total += visit(&path, root, depth + 1, out)?;
            } else if file_type.is_file() {
                let size = entry.metadata()?.len();
                total += size;
                out.files.push(FileInfo {
                    extension: path.extension().and_then(OsStr::to_str).map(str::to_lowercase),
                    path: path.strip_prefix(root).unwrap().to_owned(),
                    size,
                    depth,
                });
            }
        }
        out.dir_sizes.insert(dir.strip_prefix(root).unwrap().to_path_buf(), total);
        Ok(total)
    }
    let mut out = Walk::default();
    visit(root, root, 0, &mut out)?;
    Ok(out)
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "K", "M", "G"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes}B") } else { format!("{value:.1}{}", UNITS[unit]) }
}

fn content_hash(path: &Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut buffer = [0u8; 512];
    let mut hash = 0xcbf29ce484222325u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hash);
        }
        for &byte in &buffer[..n] {
            hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3);
        }
    }
}

fn duplicates(root: &Path, files: &[FileInfo]) -> io::Result<Vec<Vec<String>>> {
    let mut by_size: HashMap<u64, Vec<&FileInfo>> = HashMap::new();
    for file in files.iter().filter(|f| f.size > 0) {
        by_size.entry(file.size).or_default().push(file);
    }
    let mut groups = Vec::new();
    for candidates in by_size.values().filter(|c| c.len() > 1) {
        let mut by_hash: HashMap<u64, Vec<String>> = HashMap::new();
        for file in candidates {
            by_hash.entry(content_hash(&root.join(&file.path))?).or_default().push(show(&file.path));
        }
        groups.extend(by_hash.into_values().filter(|g| g.len() > 1));
    }
    groups.iter_mut().for_each(|g| g.sort());
    groups.sort();
    Ok(groups)
}

/// Paths are printed with `/` on every system.
fn show(path: &Path) -> String {
    let parts: Vec<_> = path.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    if parts.is_empty() { ".".to_string() } else { parts.join("/") }
}

fn create_tree(root: &Path) -> io::Result<usize> {
    let files: [(&str, usize, u8); 12] = [
        ("README.md", 1200, b'r'),
        ("Cargo.toml", 310, b'c'),
        ("src/main.rs", 4096, b'm'),
        ("src/lib.rs", 9000, b'l'),
        ("src/util/strings.rs", 2500, b's'),
        ("src/util/numbers.rs", 2500, b'n'),
        ("src/util/copy_of_strings.rs", 2500, b's'),
        ("assets/logo.PNG", 150_000, b'p'),
        ("assets/icons/small.png", 3000, b'i'),
        ("assets/icons/backup/small.png", 3000, b'i'),
        ("docs/notes.txt", 0, b' '),
        ("target/debug/app", 1_500_000, b'x'),
    ];
    for (name, size, fill) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = File::create(&path)?;
        let block = vec![fill; 4096];
        let mut left = size;
        while left > 0 {
            let n = left.min(block.len());
            file.write_all(&block[..n])?;
            left -= n;
        }
    }
    fs::create_dir_all(root.join("docs/drafts/old"))?;
    fs::create_dir(root.join("tmp"))?;
    let mut log = OpenOptions::new().create(true).append(true).open(root.join("build.log"))?;
    for step in 1..=3 {
        writeln!(log, "step {step} ok")?;
    }
    Ok(files.len() + 1)
}

fn main() -> io::Result<()> {
    let root = std::env::temp_dir().join(format!("o3_disk_usage_{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let created = create_tree(&root)?;
    let result = walk(&root)?;
    println!("{created} files created, {} found in {} folders", result.files.len(), result.dirs + 1);

    println!("-- folders");
    for (dir, size) in &result.dir_sizes {
        let depth = dir.components().count();
        if depth <= 2 {
            println!("{:>8}  {}{}", human(*size), "  ".repeat(depth), show(dir));
        }
    }
    println!("-- largest files");
    let mut by_size: Vec<&FileInfo> = result.files.iter().collect();
    by_size.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    for file in by_size.iter().take(4) {
        println!("{:>8}  {}", human(file.size), show(&file.path));
    }
    println!("-- by extension");
    let mut by_ext: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for file in &result.files {
        let entry = by_ext.entry(file.extension.as_deref().unwrap_or("(none)")).or_default();
        entry.0 += 1;
        entry.1 += file.size;
    }
    for (ext, (count, size)) in &by_ext {
        println!("{ext:<7} {count:>2} files {:>8}", human(*size));
    }
    println!("-- duplicates");
    for group in duplicates(&root, &result.files)? {
        println!("{}", group.join(" = "));
    }
    let deepest = result.files.iter().max_by_key(|f| (f.depth, f.path.clone())).unwrap();
    println!("deepest file: {} at depth {}", show(&deepest.path), deepest.depth);
    println!("empty folders: {:?}", result.empty_dirs.iter().map(|p| show(p)).collect::<Vec<_>>());
    println!("empty files: {:?}", result.files.iter().filter(|f| f.size == 0).map(|f| show(&f.path)).collect::<Vec<_>>());
    println!("build.log says: {:?}", fs::read_to_string(root.join("build.log"))?.lines().last());

    // Rename, copy, remove; then look again.
    fs::rename(root.join("docs/notes.txt"), root.join("docs/drafts/notes.md"))?;
    let copied = fs::copy(root.join("src/lib.rs"), root.join("tmp/lib.rs.bak"))?;
    fs::remove_dir_all(root.join("target"))?;
    fs::remove_file(root.join("src/util/copy_of_strings.rs"))?;
    let after = walk(&root)?;
    println!("copied {copied} bytes; now {} files, {} in total (was {})", after.files.len(), human(after.dir_sizes[Path::new("")]), human(result.dir_sizes[Path::new("")]));
    let stem_and_parent = |p: &str| {
        let path = Path::new(p);
        format!("{:?} in {:?} ext {:?}", path.file_stem().unwrap(), path.parent().map(show), path.extension())
    };
    println!("{}", stem_and_parent("docs/drafts/notes.md"));
    println!("{}", stem_and_parent("archive.tar.gz"));
    println!("{}", stem_and_parent(".hidden"));

    match fs::read_dir(root.join("no/such/folder")) {
        Ok(_) => println!("unexpected"),
        Err(e) => println!("missing folder: {:?}", e.kind()),
    }
    match fs::remove_dir(root.join("src")) {
        Ok(()) => println!("unexpected"),
        Err(e) => println!("removing a full folder fails: {}", e.kind() == io::ErrorKind::DirectoryNotEmpty),
    }
    println!("create_new on an existing file: {:?}", OpenOptions::new().write(true).create_new(true).open(root.join("README.md")).map(|_| ()).map_err(|e| e.kind()));
    fs::remove_dir_all(&root)?;
    println!("cleaned up: {}", !root.exists());
    File::open(root.join("README.md"))?;
    println!("not reached");
    Ok(())
}
