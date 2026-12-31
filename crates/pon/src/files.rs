//! Read the main file each time. For the other files of a program, read again only what may have changed.
//!
//! For each file and folder that was asked for, one `stat` in each round tells whether it is as it was. An unchanged time is only
//! believed if the last change was long before we read: a second change in the same tick of the clock of a file system would not show.
//! Otherwise the text is read again and compared.
use pon_front::files::{Parts, asks};
use pon_ir::Diag;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The slowest clock of a file system still in use, that of FAT, goes in steps of 2 seconds.
const TICK: i128 = 2_100_000_000;
const TRIES: usize = 3;

/// Why there is no text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// Not allowed for this process. Another one of the same user may be: macOS asks for each program.
    Denied,
    /// Not UTF-8 from this byte on.
    NotText(u32),
    Other(String),
}
impl Problem {
    /// The code and the message of an error about the file `f`.
    fn says(self, f: &str) -> (&'static str, String) {
        match self {
            Problem::Denied => ("cannot-read", format!("cannot read {f}: permission denied")),
            Problem::NotText(n) => ("invalid-utf8", format!("the file `{f}` is not valid UTF-8 at byte {n}")),
            Problem::Other(why) => ("cannot-read", format!("cannot read {f}: {why}")),
        }
    }
}

/// Who knows what a path leads to.
pub trait Files {
    /// Is there anything at this path?
    fn has(&mut self, path: &Path) -> bool;
    /// The text of a file. As long as it stays the same, so does the `Arc`.
    fn text(&mut self, path: &Path) -> Result<Arc<str>, Problem>;
}

/// What macros made of the files of a program, and what they made of them for tests.
pub type Made = [pon_front::macros::Expanded; 2];
/// The crates of a program beside that of its first file. `names`: what that one calls them, see `pon_front::files::Crates`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Crates { pub names: Vec<(Box<str>, u16)>, pub others: Vec<Crate>, pub is: About }
/// What a package says about itself: its features that are wanted, and the variables that cargo has for `env!` in it.
/// `shown`: the name of its first file for `file!` and in errors, if it is not the path that leads there. `examples`: would cargo run those in its doc comments? `main`: must it have a `main`, also for `check`?
#[derive(Clone, PartialEq, Debug, Default)]
pub struct About { /** Is what is only for tests taken out? */ pub bare: bool, pub examples: bool, pub main: bool, pub shown: Box<str>, pub features: Vec<Box<str>>, pub variables: std::sync::Arc<[(Box<str>, Box<str>)]> }
impl Crates {
    /// Of a file without a package.
    #[cfg(test)]
    pub fn none() -> Crates { Crates::default() }
    /// Must the text be read for this program alone?
    pub fn matter(&self) -> bool { !self.others.is_empty() || !self.is.features.is_empty() || self.is.bare }
    /// Of the crate with this number, 0 for that of the first file.
    pub fn about(&self, k: usize) -> &About { k.checked_sub(1).map_or(&self.is, |k| &self.others[k].is) }
    /// As bytes for the background process: each text with its length before it.
    pub fn write(&self, out: &mut Vec<u8>) {
        fn text(out: &mut Vec<u8>, s: &str) { number(out, s.len()); out.extend_from_slice(s.as_bytes()) }
        fn number(out: &mut Vec<u8>, n: usize) { out.extend_from_slice(&(n as u32).to_le_bytes()) }
        fn names(out: &mut Vec<u8>, of: &[(Box<str>, u16)]) { number(out, of.len()); for (n, k) in of { text(out, n); number(out, *k as usize) } }
        fn about(out: &mut Vec<u8>, a: &About) { number(out, a.bare as usize + 2 * a.examples as usize + 4 * a.main as usize); text(out, &a.shown); number(out, a.features.len()); for f in &a.features { text(out, f) } number(out, a.variables.len()); for (n, v) in &*a.variables { text(out, n); text(out, v) } }
        names(out, &self.names);
        about(out, &self.is);
        number(out, self.others.len());
        for c in &self.others { text(out, &c.path); text(out, &c.file.to_string_lossy()); names(out, &c.names); about(out, &c.is) }
    }
    /// The same back, and what follows it.
    pub fn read(mut b: &[u8]) -> Option<(Crates, &[u8])> {
        fn number(b: &mut &[u8]) -> Option<usize> { let (n, rest) = b.split_first_chunk::<4>()?; *b = rest; Some(u32::from_le_bytes(*n) as usize) }
        fn text(b: &mut &[u8]) -> Option<String> { let n = number(b)?; let (s, rest) = b.split_at_checked(n)?; *b = rest; String::from_utf8(s.to_vec()).ok() }
        fn names(b: &mut &[u8]) -> Option<Vec<(Box<str>, u16)>> { (0..number(b)?).map(|_| Some((text(b)?.into(), number(b)?.try_into().ok()?))).collect() }
        fn about(b: &mut &[u8]) -> Option<About> {
            let (flags, shown) = (number(b)?, text(b)?.into());
            let features = (0..number(b)?).map(|_| Some(text(b)?.into())).collect::<Option<_>>()?;
            Some(About { bare: flags & 1 != 0, examples: flags & 2 != 0, main: flags & 4 != 0, shown, features, variables: (0..number(b)?).map(|_| Some((text(b)?.into(), text(b)?.into()))).collect::<Option<Vec<_>>>()?.into() })
        }
        let (first, is) = (names(&mut b)?, about(&mut b)?);
        let others = (0..number(&mut b)?).map(|_| Some(Crate { path: text(&mut b)?.into(), file: text(&mut b)?.into(), names: names(&mut b)?, is: about(&mut b)? })).collect::<Option<Vec<_>>>()?;
        let is_there = |n: &(Box<str>, u16)| (n.1 as usize) < others.len();
        (first.iter().all(is_there) && others.iter().all(|c| c.names.iter().all(is_there))).then_some(())?;
        Some((Crates { names: first, others, is }, b))
    }
}
/// One of them. `path`: how it is called in the names of its items. `file`: its first file, from the folder of that of the program.
#[derive(Clone, PartialEq, Debug)]
pub struct Crate { pub path: Box<str>, pub file: PathBuf, pub names: Vec<(Box<str>, u16)>, pub is: About }
/// Where a program stands, and who can read there.
pub struct Place<'a> {
    /// Its first file as the user wrote it. The others are shown beside it, as rustc does.
    pub file: &'a str,
    /// The folder of that file.
    pub base: PathBuf,
    pub files: &'a mut dyn Files,
    /// From the last time.
    pub made: &'a mut Made,
    /// The crates that this one can name, and those that they can.
    pub crates: &'a Crates,
    /// Is this process one that others ask? What it cannot find or read is then for them to say.
    pub helps: bool,
}
impl Crates {
    /// What the first file is called, which `file` leads to.
    pub fn shown<'a>(&'a self, file: &'a str) -> &'a str { if self.is.shown.is_empty() { file } else { &self.is.shown } }
}

/// The text of a program, see `Parts`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Source { pub text: String, pub parts: Parts }
/// The names of its files as they are shown, and whether one could not be found or read. Another process may have more luck.
pub struct Shown { pub names: Vec<String>, pub lacks: bool }

/// All files of a program, as they were written.
pub struct Gathered {
    pub source: Source,
    /// The text without what `#[cfg(..)]` takes out, where all else keeps its place, if there is such.
    pub stripped: Option<String>,
    pub shown: Shown,
    /// The folder of each file.
    pub folders: Vec<PathBuf>,
    /// The crate of each, 0 for that of the first one.
    pub of: Vec<usize>,
    /// Are other parts taken out for tests?
    pub apart: bool,
    /// Why this cannot be said for one of them.
    pub wrong: Option<Diag>,
}
/// How `#[cfg(..)]` is read, with what was said last time for each file of each crate: its text, and what `pon_front::stripped` had for it.
/// One file can be in two crates: a library is made for its tests, and once more for a package that these need.
#[derive(Default)]
pub struct Strip { pub release: bool, pub testing: bool, crates: Vec<(bool, Vec<Box<str>>)>, kept: Vec<HashMap<String, (String, Result<Option<(String, bool)>, Diag>)>> }
impl Strip {
    pub fn set(&mut self, release: bool, testing: bool, crates: &Crates) {
        let same = self.crates.len() == crates.others.len() + 1 && self.crates.iter().enumerate().all(|(k, c)| (c.0, &c.1) == (crates.about(k).bare, &crates.about(k).features));
        if !same || (self.release, self.testing) != (release, testing) { *self = Strip { release, testing, crates: (0..=crates.others.len()).map(|k| (crates.about(k).bare, crates.about(k).features.clone())).collect(), kept: (0..=crates.others.len()).map(|_| HashMap::new()).collect() } }
    }
    /// `of`: the number of its crate. Others than the first one are never made for tests.
    fn of(&mut self, name: &str, text: &str, of: usize) -> &Result<Option<(String, bool)>, Diag> {
        if self.kept[of].get(name).is_none_or(|k| k.0 != text) {
            let is = if text.contains('#') || text.contains("cfg!") { pon_front::stripped(text, self.release, self.testing && of == 0, &self.crates[of].1, self.crates[of].0) } else { Ok(None) };
            self.kept[of].insert(name.into(), (text.into(), is));
        }
        &self.kept[of][name].1
    }
}

/// More than this around each other must be a link that leads back.
const DEPTH: usize = 100;
const MOST: usize = 10_000;

/// `text`, and if it is one of `several` files, those that it asks for with `mod name;`, those that they ask for, and so on.
pub fn gather(text: String, several: bool, place: &mut Place, mut strip: Option<&mut Strip>) -> Gathered {
    let mut g = Gathered { source: Source { text, parts: Parts::default() }, stripped: None, shown: Shown { names: vec![place.crates.shown(place.file).into()], lacks: false }, folders: vec![place.base.clone()], of: vec![0], apart: false, wrong: None };
    let crates = place.crates;
    // The part of a new file that is there, which is put at the end of the text.
    let read = |g: &mut Gathered, strip: &mut Option<&mut Strip>, from: usize, of: usize| {
        let Some(strip) = strip else { return };
        match strip.of(g.shown.names.last().unwrap(), &g.source.text[from..], of) {
            Ok(None) => if let Some(s) = &mut g.stripped { s.push_str(&g.source.text[s.len()..]) },
            Ok(Some((text, apart))) => {
                let s = g.stripped.get_or_insert_default();
                s.push_str(&g.source.text[s.len()..from]);
                s.push_str(text);
                g.apart |= *apart && of == 0 && !crates.is.bare;
            }
            Err(d) => if g.wrong.is_none() { g.wrong = Some(Diag { start: d.start + from as u32, end: d.end + from as u32, fix: None, ..d.clone() }) },
        }
    };
    read(&mut g, &mut strip, 0, 0);
    let mut wanted = if several { asks(g.stripped.as_ref().unwrap_or(&g.source.text)) } else { vec![] };
    if wanted.is_empty() && crates.others.is_empty() || g.wrong.is_some() { return g }
    // For each file: its path from the base, where the modules in it are looked for, how many are around it, and of which crate it is.
    let mut files: Vec<(PathBuf, PathBuf, usize, usize)> = vec![(Path::new(place.file).file_name().map(PathBuf::from).unwrap_or_default(), PathBuf::new(), 0, 0)];
    g.source.parts.list.push((0, g.source.text.len() as u32));
    let around = |p: &Path| p.parent().unwrap_or(Path::new("")).to_path_buf();
    // A file of the crate `of`, which is beside or below its first one.
    let name = |p: &Path, of: usize| {
        let (first, from) = match of { 0 => (crates.shown(place.file), PathBuf::new()), k => (&*crates.others[k - 1].is.shown, around(&crates.others[k - 1].file)) };
        around(Path::new(first)).join(p.strip_prefix(from).unwrap_or(p)).to_string_lossy().into_owned()
    };
    // The first files of the others come right after that, as if they had no `mod name;`.
    for (k, c) in crates.others.iter().enumerate() {
        let from = g.source.text.len() + 1;
        let text = match place.files.text(&place.base.join(&c.file)) {
            Ok(text) if from + text.len() < i32::MAX as usize => text,
            Ok(_) => { g.source.parts.wrong.push((from as u32, Diag { code: "file-too-large", message: "a program of more than 2 GB is not supported".into(), start: from as u32, end: from as u32, fix: None })); "".into() }
            // It stands at the beginning of the file, in which there is nothing then.
            Err(p) => {
                g.shown.lacks |= !matches!(p, Problem::NotText(_));
                let (code, message) = p.says(&c.is.shown);
                g.source.parts.wrong.push((from as u32, Diag { code, message, start: from as u32, end: from as u32, fix: None }));
                "".into()
            }
        };
        for t in ["\n", &*text] { g.source.text.push_str(t) }
        g.source.parts.list.push((from as u32, g.source.text.len() as u32));
        g.source.parts.crates.others.push((c.path.clone(), files.len() as u32));
        g.shown.names.push((*c.is.shown).into());
        g.folders.push(place.base.join(c.file.parent().unwrap_or(Path::new(""))));
        files.push((c.file.clone(), c.file.parent().unwrap_or(Path::new("")).into(), 0, k + 1));
        g.of.push(k + 1);
        read(&mut g, &mut strip, from, k + 1);
        if g.wrong.is_some() { return g }
    }
    if !crates.others.is_empty() { g.source.parts.crates.names = std::iter::once(&crates.names).chain(crates.others.iter().map(|c| &c.names)).cloned().collect() }
    let mut n = 0;
    loop {
        let start = g.source.parts.start(n);
        for ask in std::mem::take(&mut wanted) {
            let (own, folder, depth, of) = &files[n];
            let of = *of;
            let (at, mut folder, depth) = ((start + ask.at.0, start + ask.at.1), folder.clone(), depth + 1);
            folder.extend(ask.inside.iter().map(|m| &**m));
            let mut may: Vec<PathBuf> = ["rs", "pon"].iter().flat_map(|e| [folder.join(format!("{}.{e}", ask.name)), folder.join(&*ask.name).join(format!("mod.{e}"))]).collect();
            let circular = may.contains(own);
            may.retain(|p| place.files.has(&place.base.join(p)));
            let wrong = |code, message| Diag { code, message, start: at.0, end: at.1, fix: None };
            let m = &ask.name;
            let found = match &may[..] {
                [] => {
                    g.shown.lacks = true;
                    let f = |p: PathBuf| name(&folder.join(p), of);
                    Err(wrong("missing-file", format!("there is no file for the module `{m}`; create `{}` or `{}`, or write the module here: `mod {m} {{ .. }}`", f(format!("{m}.rs").into()), f(Path::new(&**m).join("mod.rs")))))
                }
                [_] if circular => Err(wrong("circular-module", format!("the file `{}` would be a module of itself", name(own, of)))),
                [_] if depth > DEPTH || files.len() >= MOST => Err(wrong("too-deep", format!("the module `{m}` is one too many: there can be {DEPTH} files around each other, and {MOST} in all"))),
                [path] => place.files.text(&place.base.join(path)).map_err(|p| {
                    let f = name(path, of);
                    if !matches!(p, Problem::NotText(_)) { g.shown.lacks = true }
                    let (code, message) = p.says(&f);
                    wrong(code, message)
                }).and_then(|t| if g.source.text.len() + t.len() < i32::MAX as usize { Ok(t) } else { Err(wrong("file-too-large", "a program of more than 2 GB is not supported".into())) }),
                [a, b, ..] => Err(wrong("ambiguous-file", format!("both `{}` and `{}` can be the module `{m}`; delete or rename one of them", name(a, of), name(b, of)))),
            };
            match found {
                Err(d) => g.source.parts.wrong.push((at.0, d)),
                Ok(text) => {
                    // Also an unfinished last line ends here.
                    let all = &mut g.source;
                    all.text.push('\n');
                    let from = all.text.len();
                    all.text.push_str(&text);
                    all.parts.mods.push((at.0, files.len() as u32));
                    all.parts.list.push((from as u32, all.text.len() as u32));
                    g.shown.names.push(name(&may[0], of));
                    g.folders.push(place.base.join(may[0].parent().unwrap_or(Path::new(""))));
                    files.push((may.swap_remove(0), folder.join(&*ask.name), depth, of));
                    g.of.push(of);
                    read(&mut g, &mut strip, from, of);
                }
            }
        }
        n += 1;
        if n == files.len() || g.wrong.is_some() {
            // Those of the first files of other crates came before those of the first one.
            if !crates.others.is_empty() { g.source.parts.wrong.sort_by_key(|w| w.0) }
            return g
        }
        wanted = asks(&g.stripped.as_ref().unwrap_or(&g.source.text)[g.source.parts.range(n, "")]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stamp { dev: u64, ino: u64, size: u64, modified: i128, changed: i128 }
impl Stamp {
    /// Windows tells the number of a file only through a handle; the time when it was made stands for it.
    #[cfg(windows)]
    fn of(m: &std::fs::Metadata) -> Stamp {
        use std::os::windows::fs::MetadataExt;
        // From 1601 on, in steps of 100 ns.
        let modified = (m.last_write_time() as i128 - 116_444_736_000_000_000) * 100;
        Stamp { dev: 0, ino: m.creation_time(), size: m.file_size(), modified, changed: modified }
    }
    #[cfg(unix)]
    fn of(m: &std::fs::Metadata) -> Stamp {
        use std::os::unix::fs::MetadataExt;
        let time = |s: i64, ns: i64| s as i128 * 1_000_000_000 + ns as i128;
        Stamp { dev: m.dev(), ino: m.ino(), size: m.size(), modified: time(m.mtime(), m.mtime_nsec()), changed: time(m.ctime(), m.ctime_nsec()) }
    }
    /// Would every change after the time `now` give another stamp? A time ahead of our clock says nothing. On Windows
    /// another file can have the same one, so there all is read again.
    fn is_old(&self, now: i128) -> bool { cfg!(unix) && self.changed.max(self.modified) + TICK < now }
}
fn now() -> i128 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128) }

struct Kept { stamp: Stamp, sure: bool, round: u64, text: Result<Arc<str>, Problem> }
/// `has`: what was asked for in it.
struct Folder { stamp: Option<Stamp>, sure: bool, round: u64, has: HashMap<OsString, bool> }

#[derive(Default)]
pub struct Disk { round: u64, files: HashMap<PathBuf, Kept>, folders: HashMap<PathBuf, Folder> }

impl Disk {
    /// From here on, look at everything again.
    pub fn begin(&mut self) { self.round += 1 }
    /// Forget what nobody has asked for since `begin`.
    pub fn end(&mut self) {
        let round = self.round;
        self.files.retain(|_, f| f.round == round);
        self.folders.retain(|_, f| f.round == round);
    }

    fn folder(&mut self, path: &Path) -> &mut Folder {
        let round = self.round;
        if !self.folders.contains_key(path) { self.folders.insert(path.into(), Folder { stamp: None, sure: false, round: round.wrapping_sub(1), has: HashMap::new() }); }
        let f = self.folders.get_mut(path).unwrap();
        if f.round != round {
            f.round = round;
            let now = now();
            // An empty path is the current folder.
            let stamp = std::fs::metadata(if path.as_os_str().is_empty() { Path::new(".") } else { path }).ok().filter(|m| m.is_dir()).map(|m| Stamp::of(&m));
            if !f.sure || f.stamp != stamp { f.has.clear() }
            (f.stamp, f.sure) = (stamp, stamp.is_some_and(|s| s.is_old(now)));
        }
        f
    }
}

impl Files for Disk {
    fn has(&mut self, path: &Path) -> bool {
        let (Some(name), Some(parent)) = (path.file_name(), path.parent()) else { return false };
        let folder = self.folder(parent);
        if folder.stamp.is_none() { return false }
        if let Some(&has) = folder.has.get(name) { return has }
        let there = std::fs::symlink_metadata(path);
        // Where a link leads to can change without the folder.
        if there.as_ref().is_ok_and(|m| m.is_symlink()) { return std::fs::metadata(path).is_ok() }
        let has = there.is_ok();
        folder.has.insert(name.into(), has);
        has
    }

    fn text(&mut self, path: &Path) -> Result<Arc<str>, Problem> {
        let round = self.round;
        if let Some(k) = self.files.get_mut(path) {
            if k.round == round { return k.text.clone() }
            if k.sure && std::fs::metadata(path).is_ok_and(|m| Stamp::of(&m) == k.stamp) { k.round = round; return k.text.clone() }
        }
        let (stamp, sure, bytes) = match read(path) {
            Ok(r) => r,
            // What cannot be read is tried again each time.
            Err(e) => { self.files.remove(path); return Err(if e.kind() == ErrorKind::PermissionDenied { Problem::Denied } else { Problem::Other(e.to_string()) }) }
        };
        let old = self.files.remove(path).map(|k| k.text);
        let text = match old {
            Some(Ok(t)) if t.as_bytes() == bytes => Ok(t),
            _ => String::from_utf8(bytes).map(Arc::from).map_err(|e| Problem::NotText(e.utf8_error().valid_up_to() as u32)),
        };
        self.files.insert(path.into(), Kept { stamp, sure, round, text: text.clone() });
        text
    }
}

/// Read the main file from the caller's open handle. On Unix the background process has that handle,
/// but only the caller reopens a name (it may have different access rights).
pub fn source(path: &Path, file: &std::fs::File) -> io::Result<Vec<u8>> {
    retry(path, file, read_bytes)
}

fn retry(path: &Path, file: &std::fs::File, mut read: impl FnMut(&std::fs::File, u64) -> io::Result<Vec<u8>>) -> io::Result<Vec<u8>> {
    let (mut bytes, mut same) = read_once(Some(path), file, &mut read)?;
    for _ in 0..TRIES {
        if same { break }
        std::thread::sleep(std::time::Duration::from_millis(1));
        // An editor may have moved the old file aside without installing its replacement yet.
        let mut next = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            // Windows can keep a deleted name unavailable until the last handle closes.
            #[cfg(windows)]
            Err(e) if e.kind() == ErrorKind::PermissionDenied => continue,
            Err(e) => return Err(e),
        };
        // Opening /dev/fd/N on macOS shares the old position.
        io::Seek::rewind(&mut next)?;
        (bytes, same) = read_once(Some(path), &next, &mut read)?;
    }
    // Even a writer that never stops cannot hold up the command. Only the bytes go to the engine.
    Ok(bytes)
}

/// One stat before reading (also for the capacity, as in File::read_to_end), one afterwards.
/// The second looks up the name, checking the identity and the times together.
fn read_once(path: Option<&Path>, file: &std::fs::File, read: impl FnOnce(&std::fs::File, u64) -> io::Result<Vec<u8>>) -> io::Result<(Vec<u8>, bool)> {
    let before = opened(file)?;
    let mut bytes = read(file, before.size)?;
    // A descriptor name belongs to the caller. In another process it can name an unrelated file.
    // Even in the caller macOS reports the device of /dev/fd instead of that of the file.
    #[cfg(unix)]
    let path = path.filter(|p| !p.starts_with("/dev/fd") && !p.starts_with("/proc/self/fd") && !p.starts_with("/proc/thread-self/fd")
        && !matches!(p.to_str(), Some("/dev/stdin" | "/dev/stdout" | "/dev/stderr")));
    let after = path.map_or_else(|| opened(file), named);
    let unchanged = after.is_ok_and(|after| before == after);
    // Some virtual files (e.g. procfs) report size zero even when they have text.
    if unchanged && before.size == 0 && !bytes.is_empty() {
        file.take(i32::MAX as u64).read_to_end(&mut bytes)?;
    }
    let same = unchanged && (before.size == 0 || bytes.len() as u64 == before.size);
    // The extra byte tells us to retry. It must never become part of the program on the last try.
    if !same { bytes.truncate(before.size as usize) }
    Ok((bytes, same))
}

fn read_bytes(file: &std::fs::File, size: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve((size as usize).saturating_add(1)).map_err(io::Error::other)?;
    // Use the ordinary Read loop without File's second lookup of the size.
    // One byte beyond the reported end detects growth without chasing a writer indefinitely.
    file.take(size.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(unix)]
fn opened(file: &std::fs::File) -> io::Result<Stamp> { file.metadata().map(|m| Stamp::of(&m)) }
#[cfg(unix)]
fn named(path: &Path) -> io::Result<Stamp> { std::fs::metadata(path).map(|m| Stamp::of(&m)) }

#[cfg(windows)]
fn opened(file: &std::fs::File) -> io::Result<Stamp> {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(file: RawHandle, info: *mut u32) -> i32;
    }
    // BY_HANDLE_FILE_INFORMATION consists of 13 DWORDs, including three pairs for FILETIMEs.
    let mut info = [0u32; 13];
    // SAFETY: the handle stays open and the output has the size and alignment of that structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 { return Err(io::Error::last_os_error()) }
    let pair = |hi: usize, lo: usize| (info[hi] as u64) << 32 | info[lo] as u64;
    let modified = pair(6, 5) as i128 * 100;
    Ok(Stamp { dev: info[7] as u64, ino: pair(11, 12), size: pair(8, 9), modified, changed: modified })
}
#[cfg(windows)]
fn named(path: &Path) -> io::Result<Stamp> {
    // Keep the default sharing flags so that the check cannot block another write or rename.
    opened(&std::fs::File::open(path)?)
}

#[cfg(unix)]
pub fn background(path: Option<&Path>, file: &std::fs::File) -> io::Result<Option<Vec<u8>>> {
    let (bytes, same) = read_once(path, file, read_bytes)?;
    Ok(same.then_some(bytes))
}

/// All of a file at one time: not half of an old and half of a new one.
fn read(path: &Path) -> io::Result<(Stamp, bool, Vec<u8>)> {
    for _ in 0..TRIES {
        let mut file = std::fs::File::open(path)?;
        let (before, now) = (file.metadata()?, now());
        if before.is_dir() { return Err(ErrorKind::IsADirectory.into()) }
        if !before.is_file() { return Err(io::Error::other("this is not a regular file")) }
        if before.len() > i32::MAX as u64 { return Err(io::Error::other("files over 2 GB are not supported")) }
        let mut bytes = Vec::with_capacity(before.len() as usize + 1);
        file.read_to_end(&mut bytes)?;
        let (stamp, after) = (Stamp::of(&before), Stamp::of(&file.metadata()?));
        // Another file may stand there by now, as editors write a new one and rename it.
        if stamp == after && std::fs::metadata(path).is_ok_and(|m| Stamp::of(&m) == stamp) { return Ok((stamp, stamp.is_old(now), bytes)) }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Err(io::Error::other("the file changes all the time"))
}

/// Force a write between two reads, without depending on either thread being faster.
#[test]
fn source_beside_a_writer() {
    use std::fs::{self, File};
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("pon_source_{}.rs", std::process::id()));
    fs::write(&path, "old text").unwrap();
    let file = File::open(&path).unwrap();
    let mut calls = 0;
    let result = retry(&path, &file, |mut f, size| {
        calls += 1;
        if calls != 1 { return read_bytes(f, size) }
        let mut bytes = vec![0; 4];
        f.read_exact(&mut bytes)?;
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut w = File::create(&path).unwrap();
                w.write_all(b"new ").unwrap();
                w.write_all(b"body").unwrap();
                // Even on a slow file system clock the same-size change must be visible.
                w.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap();
            });
        });
        f.read_to_end(&mut bytes)?;
        assert_eq!(bytes, b"old body");
        Ok(bytes)
    }).unwrap();
    assert_eq!(result, b"new body");
    assert_eq!(calls, 2);
    // Replacing the name after opening must also send the reader back to the new file.
    let other = path.with_extension("new");
    fs::write(&other, "new name").unwrap();
    fs::rename(&other, &path).unwrap();
    io::Seek::rewind(&mut &file).unwrap();
    assert_eq!(source(&path, &file).unwrap(), b"new name");
    let mut attempts = 0;
    let last = retry(&path, &File::open(&path).unwrap(), |f, size| {
        attempts += 1;
        let bytes = read_bytes(f, size)?;
        File::options().append(true).open(&path)?.write_all(b"!")?;
        Ok(bytes)
    }).unwrap();
    assert_eq!(attempts, TRIES + 1);
    assert_eq!(last, format!("new name{}", "!".repeat(TRIES)).as_bytes());
    // Grow between the stat and the read on every attempt. No stray slash from the next line.
    let start = fs::read_to_string(&path).unwrap();
    let last = retry(&path, &File::open(&path).unwrap(), |f, size| {
        File::options().append(true).open(&path)?.write_all(b"// more\n")?;
        read_bytes(f, size)
    }).unwrap();
    assert_eq!(last, format!("{start}{}", "// more\n".repeat(TRIES)).as_bytes());
    // A writer that keeps appending cannot make one attempt read forever.
    let current = File::open(&path).unwrap();
    assert_eq!(read_bytes(&current, 3).unwrap(), b"new ");
    // If the name disappears, retain the complete read from the open file.
    let expected = fs::read(&path).unwrap();
    let held = File::open(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(source(&path, &held).unwrap(), expected);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("pon_files_{}_{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
        fn put(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
        /// As if the last change were long ago.
        fn age(&self, d: &mut Disk) {
            for f in d.files.values_mut() { f.sure = true }
            for f in d.folders.values_mut() { f.sure = true }
        }
    }
    impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    #[test]
    fn texts_stay_until_they_change() {
        let f = Folder::new("texts");
        let (a, b) = (f.put("a.rs", "one"), f.put("b.rs", "two"));
        let mut d = Disk::default();
        d.begin();
        let first = d.text(&a).unwrap();
        assert_eq!((&*first, &*d.text(&b).unwrap()), ("one", "two"));
        // Within a round nothing is looked at twice.
        fs::write(&a, "new").unwrap();
        assert_eq!(&*d.text(&a).unwrap(), "one");
        d.end();
        for aged in [false, true] {
            if aged { f.age(&mut d) }
            for text in ["two", "2", "two", ""] {
                fs::write(&a, text).unwrap();
                d.begin();
                assert_eq!(&*d.text(&a).unwrap(), text);
                let b2 = d.text(&b).unwrap();
                d.begin();
                assert!(Arc::ptr_eq(&b2, &d.text(&b).unwrap()));
                d.text(&a).unwrap();
                d.end();
            }
        }
        // The same size and another file, as after a rename.
        f.age(&mut d);
        fs::rename(f.put("c.rs", "owt"), &b).unwrap();
        d.begin();
        assert_eq!(&*d.text(&b).unwrap(), "owt");
        d.end();
        assert_eq!(d.files.len(), 1);
    }

    /// A change that leaves size, time and number of the file as they were is seen as long as the file is young.
    #[test]
    fn a_change_in_the_same_tick_is_seen() {
        let f = Folder::new("tick");
        let a = f.put("a.rs", "one");
        let mut d = Disk::default();
        d.begin();
        d.text(&a).unwrap();
        fs::write(&a, "two").unwrap();
        // A file system with a slow clock.
        let stamp = Stamp::of(&fs::metadata(&a).unwrap());
        d.files.get_mut(&a).unwrap().stamp = stamp;
        d.begin();
        assert_eq!(&*d.text(&a).unwrap(), "two");
        assert!(!stamp.is_old(stamp.changed + 2_000_000_000) && stamp.is_old(stamp.changed + 3_000_000_000));
        assert!(!stamp.is_old(stamp.changed - 5_000_000_000));
    }

    #[test]
    fn files_come_and_go() {
        let f = Folder::new("come");
        let paths = ["x.rs", "x/mod.rs", "x.pon", "y/z.rs"].map(|p| f.0.join(p));
        let mut d = Disk::default();
        for aged in [false, true] {
            let mut look = |f: &Folder| { if aged { f.age(&mut d) } d.begin(); let r = paths.clone().map(|p| d.has(&p)); d.end(); r };
            assert_eq!(look(&f), [false; 4]);
            f.put("x.rs", "");
            assert_eq!(look(&f), [true, false, false, false]);
            f.put("x/mod.rs", "");
            f.put("y/z.rs", "");
            assert_eq!(look(&f), [true, true, false, true]);
            fs::remove_file(&paths[0]).unwrap();
            fs::remove_dir_all(f.0.join("y")).unwrap();
            assert_eq!(look(&f), [false, true, false, false]);
            // A link that leads nowhere is nothing until there is something.
            std::os::unix::fs::symlink(f.0.join("far/t"), &paths[2]).unwrap();
            assert_eq!(look(&f), [false, true, false, false]);
            f.put("far/t", "");
            assert_eq!(look(&f), [false, true, true, false]);
            fs::remove_dir_all(f.0.join("far")).unwrap();
            assert_eq!(look(&f), [false, true, false, false]);
            fs::remove_file(&paths[2]).unwrap();
            fs::remove_dir_all(f.0.join("x")).unwrap();
        }
    }

    #[test]
    fn what_cannot_be_read() {
        let f = Folder::new("bad");
        let mut d = Disk::default();
        d.begin();
        assert!(matches!(d.text(&f.0), Err(Problem::Other(_))));
        assert!(matches!(d.text(&f.0.join("no.rs")), Err(Problem::Other(_))));
        let bad = f.0.join("bad.rs");
        fs::write(&bad, b"ab\xFFc").unwrap();
        for _ in 0..2 { d.begin(); assert_eq!(d.text(&bad), Err(Problem::NotText(2))) }
        fs::write(&bad, "good").unwrap();
        d.begin();
        assert_eq!(&*d.text(&bad).unwrap(), "good");
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bad, fs::Permissions::from_mode(0)).unwrap();
        d.begin();
        assert_eq!(d.text(&bad), Err(Problem::Denied));
    }

    /// Files that are only in here.
    #[derive(Default)]
    struct There(HashMap<PathBuf, Result<Arc<str>, Problem>>);
    impl Files for There {
        fn has(&mut self, path: &Path) -> bool { self.0.contains_key(path) }
        fn text(&mut self, path: &Path) -> Result<Arc<str>, Problem> { self.0[path].clone() }
    }
    fn gathered(file: &str, root: &str, files: &[(&str, &str)]) -> (Source, Shown) {
        let mut made = There(files.iter().map(|(p, t)| (Path::new("/b").join(p), if *t == "?" { Err(Problem::Denied) } else { Ok((*t).into()) })).collect());
        { let g = gather(root.into(), true, &mut Place { file, base: "/b".into(), files: &mut made, made: &mut Default::default(), crates: &Crates::none(), helps: false }, None); (g.source, g.shown) }
    }

    #[test]
    fn modules_stand_where_rustc_looks() {
        let (s, shown) = gathered("src/main.rs", "mod a; mod b { mod c; } mod typ;", &[
            ("a.rs", "mod x; mod y { mod z; }"), ("a/x/mod.rs", "mod w;"), ("a/x/w.pon", "w"), ("a/y/z.rs", "z"), ("b/c.rs", ""), ("typ.rs", "t"), ("x.rs", "no"),
        ]);
        assert_eq!(shown.names, ["src/main.rs", "src/a.rs", "src/b/c.rs", "src/typ.rs", "src/a/x/mod.rs", "src/a/y/z.rs", "src/a/x/w.pon"]);
        assert!(!shown.lacks && s.parts.wrong.is_empty() && s.parts.mods.is_sorted());
        let texts: Vec<&str> = (0..7).map(|n| &s.text[s.parts.range(n, "")]).collect();
        assert_eq!(texts, ["mod a; mod b { mod c; } mod typ;", "mod x; mod y { mod z; }", "", "t", "mod w;", "z", "w"]);
        for (file, want) in [("main.rs", "a.rs"), ("./main.rs", "./a.rs"), ("/x/../y/main.rs", "/x/../y/a.rs"), ("../m", "../a.rs")] {
            assert_eq!(gathered(file, "mod a;", &[("a.rs", "")]).1.names[1], want);
        }
    }

    #[test]
    fn a_file_that_cannot_be_had() {
        let say = |file: &str, root: &str, files: &[(&str, &str)]| {
            let (s, shown) = gathered(file, root, files);
            let all: Vec<String> = s.parts.wrong.iter().map(|(at, d)| format!("{}{} {} {}", if shown.lacks { "?" } else { "" }, d.code, &s.text[*at as usize..d.end as usize], d.message)).collect();
            all.join("\n")
        };
        assert!(say("m.rs", "mod a;", &[]).starts_with("?missing-file a there is no file for the module `a`; create `a.rs` or `a/mod.rs`"));
        assert!(say("s/m.rs", "mod a;", &[("a.rs", "mod b { mod c; }")]).contains("`s/a/b/c.rs` or `s/a/b/c/mod.rs`"));
        assert!(say("m.rs", "mod a;", &[("a.rs", ""), ("a.pon", "")]).starts_with("ambiguous-file a both `a.rs` and `a.pon`"));
        assert!(say("m.rs", "mod m;", &[("m.rs", "mod m;")]).starts_with("circular-module m the file `m.rs`"));
        assert!(say("m.rs", "mod a;", &[("a.rs", "?")]).starts_with("?cannot-read a cannot read a.rs: permission denied"));
        // A link that leads back.
        struct Loop;
        impl Files for Loop {
            fn has(&mut self, path: &Path) -> bool { path.ends_with("a/mod.rs") }
            fn text(&mut self, _: &Path) -> Result<Arc<str>, Problem> { Ok("mod a;".into()) }
        }
        let Gathered { source: s, shown, .. } = gather("mod a;".into(), true, &mut Place { file: "m.rs", base: "/b".into(), files: &mut Loop, made: &mut Default::default(), crates: &Crates::none(), helps: false }, None);
        assert_eq!((shown.names.len(), s.parts.wrong.len(), s.parts.wrong[0].1.code), (DEPTH + 1, 1, "too-deep"));
    }

    /// While somebody writes, each text is a whole one.
    #[test]
    fn beside_a_writer() {
        let f = Folder::new("writer");
        let a = f.put("a.rs", &"0".repeat(300_000));
        let end = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| for n in (0..10).cycle() {
                if end.load(std::sync::atomic::Ordering::Relaxed) { break }
                let new = f.0.join("a.tmp");
                fs::write(&new, n.to_string().repeat(300_000 - n * 7)).unwrap();
                fs::rename(&new, &a).unwrap();
            });
            let mut d = Disk::default();
            let mut seen = std::collections::HashSet::new();
            for _ in 0..200 {
                d.begin();
                let Ok(t) = d.text(&a) else { continue };
                let n = t.as_bytes()[0];
                assert!(t.bytes().all(|b| b == n) && t.len() == 300_000 - (n - b'0') as usize * 7);
                seen.insert(n);
            }
            end.store(true, std::sync::atomic::Ordering::Relaxed);
            assert!(seen.len() > 1);
        });
    }
}
