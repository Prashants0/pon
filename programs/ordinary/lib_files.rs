use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> io::Result<Self> { let p = env::temp_dir().join(format!("{name}-{}", std::process::id())); if p.exists() { fs::remove_dir_all(&p)? } fs::create_dir_all(&p)?; Ok(TempDir(p)) }
    fn path(&self) -> &Path { &self.0 }
}
impl Drop for TempDir { fn drop(&mut self) { if let Err(e) = fs::remove_dir_all(&self.0) { eprintln!("{e}") } } }

fn walk(dir: &Path, f: &mut dyn FnMut(&Path, u64)) -> io::Result<()> {
    let mut all = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    all.sort_by_key(|e| e.file_name());
    for e in all { let (path, meta) = (e.path(), e.metadata()?); if meta.is_dir() { walk(&path, f)? } else { f(&path, meta.len()) } }
    Ok(())
}
#[derive(Debug, PartialEq, Clone, Copy)]
struct Header { magic: [u8; 4], version: u16, count: u32 }
impl Header {
    const SIZE: usize = 10;
    fn write(&self, w: &mut impl Write) -> io::Result<()> { w.write_all(&self.magic)?; w.write_all(&self.version.to_le_bytes())?; w.write_all(&self.count.to_be_bytes()) }
    fn read(r: &mut impl Read) -> io::Result<Header> {
        let mut b = [0; Self::SIZE];
        r.read_exact(&mut b)?;
        let magic: [u8; 4] = b[..4].try_into().unwrap();
        if &magic != b"TOVI1" { return Err(io::Error::new(ErrorKind::InvalidData, format!("bad magic {:?}", magic.escape_ascii().to_string()))) }
        Ok(Header { magic, version: u16::from_le_bytes([b[4], b[5]]), count: u32::from_be_bytes(b[6..].try_into().expect("4 bytes")) })
    }
}
fn copy_upper(from: &Path, to: &Path) -> io::Result<u64> {
    let (r, mut w) = (BufReader::new(File::open(from)?), BufWriter::with_capacity(16, File::create(to)?));
    let mut n = 0;
    for line in r.lines() { let line = line?.to_uppercase(); writeln!(w, "{line}")?; n += line.len() as u64 + 1; }
    w.flush()?;
    Ok(n)
}
fn rel<'p>(p: &'p Path, base: &Path) -> String { p.strip_prefix(base).unwrap_or(p).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/") }

fn main() -> io::Result<()> {
    let tmp = TempDir::new("tovi-files")?;
    let base = tmp.path();
    for (name, text) in [("a.txt", "one\ntwo\nthree"), ("sub/b.txt", "x"), ("sub/deep/c.md", "# title\n\ntext ü\n"), ("sub/.hidden", "")] { let p = base.join(name); fs::create_dir_all(p.parent().unwrap())?; fs::write(&p, text)?; }
    let mut by: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    walk(base, &mut |p, len| { println!("{:<16}{len:>4}", rel(p, base)); let e = by.entry(p.extension().map_or("-".into(), |e| e.to_string_lossy().into_owned())).or_default(); e.0 += 1; e.1 += len; })?;
    println!("{by:?}");
    println!("{} {:?}", copy_upper(&base.join("sub/deep/c.md"), &base.join("C.MD"))?, fs::read_to_string(base.join("C.MD"))?);
    let log = base.join("log.txt");
    for i in 0..3 { let mut f = OpenOptions::new().create(true).append(true).open(&log)?; writeln!(f, "entry {i}")?; }
    let mut f = OpenOptions::new().read(true).write(true).open(&log)?;
    f.seek(SeekFrom::Start(6))?; f.write_all(b"X")?; f.seek(SeekFrom::End(-8))?;
    let mut rest = String::new(); f.read_to_string(&mut rest)?; println!("{rest:?} {:?} {}", fs::read(&log)?.iter().filter(|b| **b == b'\n').count(), f.stream_position()?);
    f.set_len(8)?; println!("{:?}", fs::read_to_string(&log)?);
    let bin = base.join("data.bin");
    let h = Header { magic: *b"TOVI1", version: 3, count: 5 };
    { let mut w = BufWriter::new(File::create(&bin)?); h.write(&mut w)?; for i in 0..h.count { w.write_all(&(i as f32 * 1.5).to_le_bytes())?; } }
    let mut r = BufReader::new(File::open(&bin)?); let got = Header::read(&mut r)?; let mut body = vec![]; let n = r.read_to_end(&mut body)?;
    println!("{} {n} {:?}", got == h, body.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>());
    println!("{:?}", Header::read(&mut &b"PNG\x89......"[..]).map_err(|e| (e.kind(), e.to_string())));
    println!("{:?}", Header::read(&mut io::empty()).unwrap_err().kind());
    fs::rename(&bin, base.join("moved.bin"))?; println!("{} {:?}", bin.try_exists()?, File::open(&bin).map(|_| ()).map_err(|e| e.kind()));
    println!("{:?} {:?}", fs::copy(base.join("a.txt"), base.join("copy.txt"))?, fs::remove_dir(base.join("sub")).is_err());
    match fs::read_to_string(base.join("nothing")) { Err(e) if e.kind() == ErrorKind::NotFound => println!("not there"), other => println!("{other:?}") }
    let p = Path::new("/usr/local/../lib/x.tar.gz");
    println!("{:?} {:?} {:?} {:?} {}", p.file_name(), p.file_stem(), p.extension(), p.parent().and_then(Path::parent), p.is_absolute());
    println!("{:?} {}", p.with_extension("zip"), p.ancestors().count());
    let mut q = PathBuf::from("a/b"); q.push("c.txt"); q.set_file_name("d.rs"); print!("{} ", q.display()); println!("{} {:?}", q.pop(), q.as_path()); println!("{:?}", ["x", "y.z"].iter().collect::<PathBuf>().join("/abs"));
    println!("{}", q.starts_with("a") && !q.ends_with("a") && Path::new("a//b/.").components().eq(q.components()));
    println!("{:?}", BufReader::new(File::open(base.join("a.txt"))?).split(b'\n').map(|l| l.map(|l| l.len())).collect::<io::Result<Vec<_>>>()?);
    let mut two = File::open(base.join("a.txt"))?.take(3).chain(&b"-end"[..]); let mut s = String::new(); two.read_to_string(&mut s)?; println!("{s} {:?}", env::var_os("TOVI_SURELY_UNSET").as_deref().map(OsStr::len));
    Ok(())
}
