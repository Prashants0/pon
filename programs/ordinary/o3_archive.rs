//! A simple archive format written and read through `std::io` traits, kept in memory with `Cursor`.
use std::error::Error;
use std::fmt;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 4] = b"ARC1";

#[derive(Debug)]
enum ArchiveError {
    Io(io::Error),
    BadMagic([u8; 4]),
    NameTooLong(usize),
    BadName(std::string::FromUtf8Error),
    Checksum { name: String, stored: u32, actual: u32 },
    NotFound(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Io(e) => write!(f, "i/o: {e}"),
            ArchiveError::BadMagic(m) => write!(f, "not an archive (starts with {m:?})"),
            ArchiveError::NameTooLong(n) => write!(f, "name of {n} bytes is too long"),
            ArchiveError::BadName(e) => write!(f, "name is not text: {e}"),
            ArchiveError::Checksum { name, stored, actual } => {
                write!(f, "{name}: checksum {actual:08x} does not match stored {stored:08x}")
            }
            ArchiveError::NotFound(name) => write!(f, "{name}: no such entry"),
        }
    }
}

impl Error for ArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ArchiveError::Io(e) => Some(e),
            ArchiveError::BadName(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for ArchiveError {
    fn from(e: io::Error) -> Self {
        ArchiveError::Io(e)
    }
}

impl From<std::string::FromUtf8Error> for ArchiveError {
    fn from(e: std::string::FromUtf8Error) -> Self {
        ArchiveError::BadName(e)
    }
}

type Result<T, E = ArchiveError> = std::result::Result<T, E>;

fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811c9dc5u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x01000193))
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    name: String,
    mode: u16,
    size: u64,
    offset: u64,
    checksum: u32,
}

struct Writer<W: Write> {
    out: W,
    entries: usize,
    bytes: u64,
}

impl<W: Write> Writer<W> {
    fn new(mut out: W) -> Result<Self> {
        out.write_all(MAGIC)?;
        Ok(Writer { out, entries: 0, bytes: 4 })
    }

    fn add(&mut self, name: &str, mode: u16, mut data: impl Read) -> Result<u64> {
        let name_len = u8::try_from(name.len()).map_err(|_| ArchiveError::NameTooLong(name.len()))?;
        let mut content = Vec::new();
        data.read_to_end(&mut content)?;
        self.out.write_all(&[name_len])?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(&mode.to_le_bytes())?;
        self.out.write_all(&(content.len() as u64).to_le_bytes())?;
        self.out.write_all(&checksum(&content).to_le_bytes())?;
        self.out.write_all(&content)?;
        self.entries += 1;
        self.bytes += 1 + name.len() as u64 + 2 + 8 + 4 + content.len() as u64;
        Ok(content.len() as u64)
    }

    fn finish(mut self) -> Result<W> {
        self.out.write_all(&[0])?;
        self.out.flush()?;
        Ok(self.out)
    }
}

struct Reader<R> {
    input: R,
    index: Vec<Entry>,
}

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buffer = [0u8; N];
    input.read_exact(&mut buffer)?;
    Ok(buffer)
}

impl<R: Read + Seek> Reader<R> {
    fn open(mut input: R) -> Result<Self> {
        let magic = read_array::<4>(&mut input)?;
        if &magic != MAGIC {
            return Err(ArchiveError::BadMagic(magic));
        }
        let mut index = Vec::new();
        loop {
            let [name_len] = read_array(&mut input)?;
            if name_len == 0 {
                break;
            }
            let mut name = vec![0; name_len as usize];
            input.read_exact(&mut name)?;
            let mode = u16::from_le_bytes(read_array(&mut input)?);
            let size = u64::from_le_bytes(read_array(&mut input)?);
            let checksum = u32::from_le_bytes(read_array(&mut input)?);
            let offset = input.stream_position()?;
            input.seek(SeekFrom::Current(size as i64))?;
            index.push(Entry { name: String::from_utf8(name)?, mode, size, offset, checksum });
        }
        Ok(Reader { input, index })
    }

    fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        let entry = self.index.iter().find(|e| e.name == name).ok_or_else(|| ArchiveError::NotFound(name.to_owned()))?;
        self.input.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::with_capacity(entry.size as usize);
        self.input.by_ref().take(entry.size).read_to_end(&mut data)?;
        if (data.len() as u64) < entry.size {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        let actual = checksum(&data);
        if actual != entry.checksum {
            return Err(ArchiveError::Checksum { name: name.to_string(), stored: entry.checksum, actual });
        }
        Ok(data)
    }

    fn lines(&mut self, name: &str) -> Result<Vec<String>> {
        let data = self.read(name)?;
        Ok(BufReader::new(&data[..]).lines().collect::<io::Result<_>>()?)
    }
}

/// A writer that counts and can be told to fail, to see errors travel through `?`.
struct Limited {
    inner: Vec<u8>,
    limit: usize,
}

impl Write for Limited {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let room = self.limit - self.inner.len();
        if room == 0 {
            return Err(io::Error::new(io::ErrorKind::StorageFull, "disk quota reached"));
        }
        let n = room.min(buf.len());
        self.inner.extend_from_slice(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn mode_string(mode: u16) -> String {
    (0..9).rev().map(|bit| if mode >> bit & 1 == 1 { ['x', 'w', 'r'][bit % 3] } else { '-' }).collect()
}

fn build<W: Write>(out: W) -> Result<W> {
    let mut writer = Writer::new(out)?;
    let csv: String = (1..=40).map(|i| format!("{i},{},{:.3}\n", i * i, (i as f64).sqrt())).collect();
    let binary: Vec<u8> = (0..=255u8).cycle().take(1000).collect();
    writer.add("readme.txt", 0o644, &b"Archive demo\nsecond line\n\nlast line without newline"[..])?;
    writer.add("data/squares.csv", 0o640, csv.as_bytes())?;
    writer.add("bin/tool", 0o755, Cursor::new(binary))?;
    writer.add("empty", 0o600, io::empty())?;
    writer.add("zeros", 0o444, io::repeat(0).take(300))?;
    println!("wrote {} entries, {} bytes", writer.entries, writer.bytes + 1);
    writer.finish()
}

fn run() -> Result<(), Box<dyn Error>> {
    let bytes = build(Vec::new())?;
    let mut reader = Reader::open(Cursor::new(&bytes))?;
    for entry in &reader.index {
        println!("{} {:>5} {:08x} @{:<5} {}", mode_string(entry.mode), entry.size, entry.checksum, entry.offset, entry.name);
    }
    println!("total content: {} of {} bytes", reader.index.iter().map(|e| e.size).sum::<u64>(), bytes.len());
    let lines = reader.lines("readme.txt")?;
    println!("readme: {lines:?}");
    let csv = reader.lines("data/squares.csv")?;
    let sum: u64 = csv.iter().filter_map(|l| l.split(',').nth(1)?.parse::<u64>().ok()).sum();
    println!("csv: {} lines, sum of squares {sum}, last {:?}", csv.len(), csv.last());
    println!("tool: {:?}...", &reader.read("bin/tool")?[250..260]);
    println!("empty: {:?}, zeros all zero: {}", reader.read("empty")?, reader.read("zeros")?.iter().all(|&b| b == 0));
    if let Err(e) = reader.read("missing.txt") {
        println!("error: {e}");
    }

    let mut damaged = bytes.clone();
    let at = reader.index[1].offset as usize + 10;
    damaged[at] ^= 0x20;
    let mut reader = Reader::open(Cursor::new(damaged))?;
    println!("damaged: {}", reader.read("data/squares.csv").unwrap_err());
    println!("but readme still reads: {}", reader.read("readme.txt").is_ok());

    for (what, data) in [("wrong magic", b"ZIP!rest".to_vec()), ("cut", bytes[..bytes.len() / 2].to_vec()), ("empty", vec![])] {
        match Reader::open(Cursor::new(data)) {
            Ok(r) => println!("{what}: opened with {} entries", r.index.len()),
            Err(e) => println!("{what}: {e}; source: {:?}", e.source().map(|s| s.to_string())),
        }
    }
    let mut bad_name = b"ARC1\x02\xff\xfe".to_vec();
    bad_name.extend([0u8; 15]);
    println!("bad name: {}", Reader::open(Cursor::new(bad_name)).err().unwrap());
    let long = "x".repeat(300);
    println!("long name: {}", Writer::new(io::sink())?.add(&long, 0, io::empty()).unwrap_err());

    let quota = build(Limited { inner: Vec::new(), limit: 1200 });
    match &quota {
        Err(ArchiveError::Io(e)) => println!("quota: {e} ({:?})", e.kind()),
        other => println!("quota: unexpected {:?}", other.as_ref().map(|l| l.inner.len())),
    }
    quota?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("failed: {e}");
        std::process::exit(2);
    }
}
