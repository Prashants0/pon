// Typical: a file is written, read and searched.
use std::io::{self, BufRead, BufReader, Read, Write, Seek, SeekFrom};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::collections::BTreeMap;
#[derive(Debug)]
enum AppError { Io(io::Error), Parse { line: usize, msg: String } }
impl From<io::Error> for AppError { fn from(e: io::Error) -> Self { AppError::Io(e) } }
impl std::fmt::Display for AppError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { match self { AppError::Io(e) => write!(f, "io: {e}"), AppError::Parse { line, msg } => write!(f, "line {line}: {msg}") } } }
impl std::error::Error for AppError {}
type Res<T> = std::result::Result<T, AppError>;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Record<'a> { name: &'a str, age: u32, tags: Vec<&'a str> }
fn parse_csv(text: &str) -> Res<Vec<Record<'_>>> {
    text.lines().enumerate().skip(1).filter(|(_, l)| !l.trim().is_empty()).map(|(i, l)| {
        let mut parts = l.splitn(3, ',').map(str::trim);
        let (Some(name), Some(age)) = (parts.next(), parts.next()) else { return Err(AppError::Parse { line: i + 1, msg: "too few".into() }) };
        let age = age.parse().map_err(|e| AppError::Parse { line: i + 1, msg: format!("{e}") })?;
        Ok(Record { name, age, tags: parts.next().map(|t| t.split(';').filter(|s| !s.is_empty()).collect()).unwrap_or_default() })
    }).collect()
}
struct Config { sections: BTreeMap<String, BTreeMap<String, String>> }
impl Config {
    fn load(r: impl BufRead) -> Res<Self> {
        let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut cur = String::from("global");
        for (n, line) in r.lines().enumerate() {
            let line = line?;
            let line = line.split_once('#').map_or(line.as_str(), |(a, _)| a).trim();
            if line.is_empty() { continue }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { cur = name.to_string(); continue }
            let Some((k, v)) = line.split_once('=') else { return Err(AppError::Parse { line: n + 1, msg: format!("no `=` in {line:?}") }) };
            sections.entry(cur.clone()).or_default().insert(k.trim().to_owned(), v.trim().trim_matches('"').to_owned());
        }
        Ok(Config { sections })
    }
    fn get<T: std::str::FromStr>(&self, s: &str, k: &str) -> Option<T> { self.sections.get(s)?.get(k)?.parse().ok() }
}
fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(dir)? { let e = e?; let p = e.path(); if e.file_type()?.is_dir() { walk(&p, out)? } else { out.push(p) } }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let dir = std::env::temp_dir().join(format!("tovi-t3-{}", std::process::id()));
    fs::create_dir_all(dir.join("a/b"))?;
    let csv = "name,age,tags\nann,31,x;y\nbob, 25 ,\n\ncy,4\n";
    fs::write(dir.join("a/in.csv"), csv)?;
    { let mut f = File::create(dir.join("a/b/log.txt"))?; writeln!(f, "first")?; f.write_all(b"second\n")?; }
    { let mut f = OpenOptions::new().append(true).open(dir.join("a/b/log.txt"))?; write!(&mut f, "third {}\n", 3)?; f.flush()?; }
    let text = fs::read_to_string(dir.join("a/in.csv"))?;
    let mut recs = parse_csv(&text)?;
    recs.sort_by(|a, b| b.age.cmp(&a.age).then_with(|| a.name.cmp(b.name)));
    println!("{recs:?}");
    println!("{}", parse_csv("h\nq,z").unwrap_err());
    let mut files = vec![]; walk(&dir, &mut files)?; files.sort();
    for f in &files { println!("{} {:?} {}", f.strip_prefix(&dir)?.display(), f.extension(), fs::metadata(f)?.len()); }
    let mut f = File::open(&files[0])?;
    f.seek(SeekFrom::Start(6))?;
    let mut buf = String::new(); f.read_to_string(&mut buf)?;
    println!("{buf:?} {}", BufReader::new(File::open(&files[0])?).lines().map_while(Result::ok).filter(|l| l.contains('d')).count());
    let c = Config::load(io::Cursor::new("a = 1\n[net]\nport = 8080 # x\nhost=\"h\"\n"))?;
    println!("{:?} {:?} {:?}", c.get::<u16>("net", "port"), c.get::<i32>("global", "a"), c.get::<String>("net", "none"));
    if let Err(e) = Config::load("[x]\nbad".as_bytes()) { println!("{e}") }
    match File::open(dir.join("none")) { Err(e) if e.kind() == io::ErrorKind::NotFound => println!("not found"), r => println!("{:?}", r.is_ok()) }
    fs::remove_dir_all(&dir)?;
    let el = start.elapsed();
    println!("{} {}", el < Duration::from_secs(20), dir.exists());
    let out = io::stdout(); let mut out = out.lock();
    for r in recs.iter().take(2) { writeln!(out, "{:<5}|{:>4}|{:^7}|", r.name, r.age, r.tags.len())?; }
    Ok(())
}
