// Normalizing and comparing file paths without the file system, over borrowed pieces of the text.
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part<'a> {
    Root,
    Current,
    Parent,
    Name(&'a str),
}

struct Parts<'a> {
    rest: &'a str,
    at_start: bool,
}

fn parts(path: &str) -> Parts<'_> {
    Parts { rest: path, at_start: true }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;
    fn next(&mut self) -> Option<Part<'a>> {
        if std::mem::take(&mut self.at_start) && self.rest.starts_with('/') {
            self.rest = self.rest.trim_start_matches('/');
            return Some(Part::Root);
        }
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let (piece, rest) = self.rest.split_once('/').unwrap_or((self.rest, ""));
            self.rest = rest;
            match piece {
                "" => continue,
                "." => return Some(Part::Current),
                ".." => return Some(Part::Parent),
                name => return Some(Part::Name(name)),
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PathError {
    AboveRoot { path: String },
    NotInside { path: String, base: String },
    Empty,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathError::AboveRoot { path } => write!(f, "`{path}` leaves the root"),
            PathError::NotInside { path, base } => write!(f, "`{path}` is not inside `{base}`"),
            PathError::Empty => f.write_str("empty path"),
        }
    }
}

impl std::error::Error for PathError {}

/// The pieces of a path without `.` and with `..` resolved; the pieces borrow from the path.
fn resolved<'a>(path: &'a str) -> Result<(bool, Vec<&'a str>), PathError> {
    if path.is_empty() {
        return Err(PathError::Empty);
    }
    let mut absolute = false;
    let mut names: Vec<&'a str> = Vec::new();
    let mut up = 0;
    for part in parts(path) {
        match part {
            Part::Root => absolute = true,
            Part::Current => {}
            Part::Parent => {
                if names.pop().is_none() {
                    if absolute {
                        return Err(PathError::AboveRoot { path: path.to_string() });
                    }
                    up += 1;
                }
            }
            Part::Name(n) => names.push(n),
        }
    }
    let mut all = vec![".."; up];
    all.extend(names);
    Ok((absolute, all))
}

fn normalize(path: &str) -> Result<String, PathError> {
    let (absolute, names) = resolved(path)?;
    Ok(match (absolute, names.is_empty()) {
        (true, _) => format!("/{}", names.join("/")),
        (false, true) => ".".to_string(),
        (false, false) => names.join("/"),
    })
}

fn join(base: &str, more: &str) -> Result<String, PathError> {
    if more.starts_with('/') { normalize(more) } else { normalize(&format!("{base}/{more}")) }
}

fn relative_to(path: &str, base: &str) -> Result<String, PathError> {
    let (pa, pn) = resolved(path)?;
    let (ba, bn) = resolved(base)?;
    if pa != ba {
        return Err(PathError::NotInside { path: path.to_string(), base: base.to_string() });
    }
    let common = pn.iter().zip(&bn).take_while(|(a, b)| a == b).count();
    let ups = std::iter::repeat("..").take(bn.len() - common);
    let pieces: Vec<&str> = ups.chain(pn[common..].iter().copied()).collect();
    Ok(if pieces.is_empty() { ".".to_string() } else { pieces.join("/") })
}

fn file_name(path: &str) -> Option<&str> {
    parts(path).filter_map(|p| if let Part::Name(n) = p { Some(n) } else { None }).last()
}

fn extension(path: &str) -> Option<&str> {
    let name = file_name(path)?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() { None } else { Some(ext) }
}

fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    let trimmed = path.trim_end_matches('/');
    std::iter::successors(Some(trimmed), |p| {
        let cut = p.rfind('/')?;
        if cut == 0 { if p.len() > 1 { Some(&p[..1]) } else { None } } else { Some(&p[..cut]) }
    })
}

fn common_prefix<'a>(paths: &[&'a str]) -> Vec<&'a str> {
    let mut all = paths.iter().map(|p| parts(p).filter_map(|x| match x {
        Part::Name(n) => Some(n),
        _ => None,
    }));
    let Some(first) = all.next() else { return vec![] };
    let mut common: Vec<&'a str> = first.collect();
    for other in all {
        let same = common.iter().zip(other).take_while(|(a, b)| **a == *b).count();
        common.truncate(same);
    }
    common
}

fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(&p, &n)
}

fn main() {
    println!("{:?}", parts("/usr//local/./bin/../lib/").collect::<Vec<_>>());
    println!("{:?}", parts("a/b").collect::<Vec<_>>());
    for p in ["/usr//local/./bin/../lib/", "a/./b/../../c", "../../x/./y", "a/..", "/", "/..", "", "./", "a/b/../../../..", "/a/b/c/../../../", "héllo/wörld/../ünï"] {
        match normalize(p) {
            Ok(n) => println!("{p:?} -> {n:?}"),
            Err(e) => println!("{p:?} -> error: {e}"),
        }
    }
    for (base, more) in [("/home/ann", "docs/a.txt"), ("/home/ann", "../bob/./b.txt"), ("/home/ann", "/etc/hosts"), ("rel", "../../up"), ("/", "../x")] {
        println!("join({base:?}, {more:?}) = {:?}", join(base, more));
    }
    for (path, base) in [("/a/b/c/d", "/a/b"), ("/a/b", "/a/b/c/d"), ("/a/x/y", "/a/b/c"), ("/a/b", "/a/b"), ("a/b", "/a"), ("x/../y/z", "y")] {
        match relative_to(path, base) {
            Ok(r) => println!("{path} from {base}: {r}"),
            Err(e) => println!("{path} from {base}: error: {e}"),
        }
    }
    for p in ["/a/b/report.final.pdf", "/a/.bashrc", "noext", "dir/", "/", "a/b/..", "archive.tar.gz"] {
        println!("{p:?}: name {:?}, extension {:?}", file_name(p), extension(p));
    }
    println!("{:?}", ancestors("/usr/local/lib/tovi/").collect::<Vec<_>>());
    println!("{:?}", ancestors("a/b/c").collect::<Vec<_>>());
    println!("{:?}", ancestors("/").collect::<Vec<_>>());
    println!("{:?}", common_prefix(&["/src/app/main.rs", "/src/app/ui/view.rs", "/src/app/ui/../model.rs"]));
    println!("{:?} {:?}", common_prefix(&["/a/b", "/c/d"]), common_prefix(&[]));
    let files = ["main.rs", "lib.rs", "main_test.rs", "notes.md", "a.rs.bak", "überprüfung.rs", ".rs"];
    for pattern in ["*.rs", "main*", "?????.*", "*", "*r*s*", "*.??", "ü*g.rs"] {
        println!("{pattern:<8} {:?}", files.iter().filter(|f| glob(pattern, f)).collect::<Vec<_>>());
    }
    let e: Box<dyn std::error::Error> = Box::new(PathError::Empty);
    println!("{e} / {e:?}");
}
