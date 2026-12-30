//! A small virtual file system with a shell.
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::io::{self, BufRead, Cursor, Read, Seek, SeekFrom, Write};

#[derive(Debug, Clone)]
enum Node { File(Vec<u8>), Dir(BTreeMap<String, Node>) }

#[derive(Debug, PartialEq, Eq)]
enum FsError { NotFound(String), NotADirectory(String), IsADirectory(String), Exists(String), Usage(&'static str) }
type FsResult<T = ()> = Result<T, FsError>;
impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, text) = match self {
            Self::NotFound(p) => (p, "no such file or directory"),
            Self::NotADirectory(p) => (p, "not a directory"),
            Self::IsADirectory(p) => (p, "is a directory"),
            Self::Exists(p) => (p, "exists already"),
            Self::Usage(u) => return write!(f, "usage: {u}"),
        };
        write!(f, "{path}: {text}")
    }
}
impl From<FsError> for io::Error {
    fn from(e: FsError) -> Self { io::Error::new(if let FsError::NotFound(_) = e { io::ErrorKind::NotFound } else { io::ErrorKind::Other }, e.to_string()) }
}

impl Node {
    fn size(&self) -> usize { match self { Node::File(d) => d.len(), Node::Dir(m) => m.values().map(Node::size).sum() } }
    fn walk<'a>(&'a self, path: &mut Vec<&'a str>, visit: &mut dyn FnMut(&[&str], &Node)) {
        visit(path, self);
        if let Node::Dir(m) = self { for (name, n) in m { path.push(name); n.walk(path, visit); path.pop(); } }
    }
}

struct Fs { root: Node, cwd: Vec<String> }
impl Fs {
    fn new() -> Self { Fs { root: Node::Dir(BTreeMap::new()), cwd: vec![] } }
    fn resolve(&self, path: &str) -> Vec<String> {
        let mut parts = if path.starts_with('/') { Vec::new() } else { self.cwd.clone() };
        for p in path.split('/') { match p { "" | "." => {} ".." => { parts.pop(); } p => parts.push(p.to_string()) } }
        parts
    }
    fn get(&self, path: &str) -> FsResult<&Node> {
        self.resolve(path).iter().try_fold(&self.root, |n, part| match n { Node::Dir(m) => m.get(part).ok_or_else(|| FsError::NotFound(path.into())), Node::File(_) => Err(FsError::NotADirectory(path.into())) })
    }
    fn parent(&mut self, path: &str) -> FsResult<(&mut BTreeMap<String, Node>, String)> {
        let mut parts = self.resolve(path);
        let name = parts.pop().ok_or_else(|| FsError::Exists("/".into()))?;
        let mut node = &mut self.root;
        for part in &parts {
            node = match node { Node::Dir(m) => m.get_mut(part).ok_or_else(|| FsError::NotFound(path.to_string()))?, Node::File(_) => return Err(FsError::NotADirectory(path.to_string())) };
        }
        match node { Node::Dir(m) => Ok((m, name)), Node::File(_) => Err(FsError::NotADirectory(path.to_string())) }
    }
    fn write(&mut self, path: &str, data: &[u8], append: bool) -> FsResult<usize> {
        let (dir, name) = self.parent(path)?;
        match dir.entry(name).or_insert_with(|| Node::File(vec![])) {
            Node::Dir(_) => Err(FsError::IsADirectory(path.to_string())),
            Node::File(d) => { if !append { d.clear(); } d.extend_from_slice(data); Ok(d.len()) }
        }
    }
    fn open(&self, path: &str) -> io::Result<Cursor<&[u8]>> {
        match self.get(path)? { Node::File(d) => Ok(Cursor::new(d.as_slice())), Node::Dir(_) => Err(FsError::IsADirectory(path.to_owned()).into()) }
    }
    fn remove(&mut self, path: &str) -> FsResult<Node> { let (d, n) = self.parent(path)?; d.remove(&n).ok_or(FsError::NotFound(path.to_string())) }
    fn run(&mut self, line: &str, out: &mut dyn Write) -> io::Result<()> {
        let mut words = line.split(' ').filter(|w| !w.is_empty());
        let Some(cmd) = words.next() else { return Ok(()) };
        let args: Vec<_> = words.collect();
        match (cmd, &args[..]) {
            ("mkdir", [p]) => { let (d, n) = self.parent(p)?; if d.contains_key(&n) { return Err(FsError::Exists(p.to_string()).into()) } d.insert(n, Node::Dir(Default::default())); }
            ("cd", [p]) => match self.get(p)? { Node::Dir(_) => self.cwd = self.resolve(p), _ => Err(FsError::NotADirectory(p.to_string()))? },
            ("pwd", []) => writeln!(out, "/{}", self.cwd.join("/"))?,
            ("echo", [text @ .., arrow @ (">" | ">>"), p]) => { let mut t = text.join(" "); t.push('\n'); self.write(p, t.as_bytes(), *arrow == ">>")?; }
            ("cat", files @ [_, ..]) => for f in files { io::copy(&mut self.open(f)?, out)?; },
            ("tail", [p]) => { let mut f = self.open(p)?; f.seek(SeekFrom::End(-6))?; let mut s = String::new(); f.read_to_string(&mut s)?; writeln!(out, "..{}", s.trim_end())?; }
            ("wc", [p]) => { let f = self.open(p)?; let (l, w) = f.lines().try_fold((0, 0), |(l, w), line| line.map(|t| (l + 1, w + t.split_whitespace().count())))?; writeln!(out, "{l} {w}")?; }
            ("ls", rest) => if let Node::Dir(m) = self.get(rest.first().unwrap_or(&"."))? { for (n, node) in m { writeln!(out, "{:>5} {n}{}", node.size(), if matches!(node, Node::Dir(_)) { "/" } else { "" })?; } },
            ("mv", [a, b]) => { let node = self.remove(a)?; let (d, n) = self.parent(b)?; d.insert(n, node); }
            ("rm", [p]) => drop(self.remove(p)?),
            ("tree", []) => { let mut s = String::new(); self.root.walk(&mut vec![], &mut |path, node| { let _ = writeln!(s, "{}{} ({})", "  ".repeat(path.len()), path.last().unwrap_or(&"/"), node.size()); }); out.write_all(s.as_bytes())?; }
            _ => return Err(FsError::Usage("mkdir cd pwd echo cat tail wc ls mv rm tree").into()),
        }
        Ok(())
    }
}

const SCRIPT: &str = "mkdir docs\ncd docs\necho hello big world > a.txt\necho second line >> a.txt\ncat a.txt\nwc a.txt\ntail a.txt\nmkdir deep\necho x > deep/x\ncd deep\npwd\ncat ../a.txt ../../docs/deep/x\ncd /\nmv docs/a.txt b.txt\nls\ntree\ncat nope\ncat docs\ncd b.txt\nmkdir docs\necho > docs\nmkdir q/r\nfly\nrm docs\nls\n";

fn main() -> io::Result<()> {
    let mut fs = Fs::new();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in Cursor::new(SCRIPT).lines() {
        let line = line?;
        writeln!(out, "$ {line}")?;
        if let Err(e) = fs.run(&line, &mut out) { writeln!(out, "{e} [{:?}]", e.kind())?; }
    }
    out.flush()
}
