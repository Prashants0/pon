//! Writes a log file with a buffered writer, then reads it back in several ways:
//! line by line, from the end (`tail`), by seeking to an index, and rotated into parts.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    const ALL: [Level; 4] = [Level::Debug, Level::Info, Level::Warn, Level::Error];

    fn name(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }

    fn parse(text: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.name() == text)
    }
}

struct Record<'a> {
    seconds: u32,
    level: Level,
    service: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// `HH:MM:SS LEVEL service: message`
    fn parse(line: &'a str) -> Option<Record<'a>> {
        let mut parts = line.splitn(3, ' ');
        let time = parts.next()?;
        let level = Level::parse(parts.next()?)?;
        let (service, message) = parts.next()?.split_once(": ")?;
        let mut seconds = 0;
        for field in time.split(':') {
            seconds = seconds * 60 + field.parse::<u32>().ok()?;
        }
        Some(Record { seconds, level, service, message })
    }
}

fn write_log(path: &Path, lines: u32) -> io::Result<u64> {
    let services = ["auth", "db", "web", "cache"];
    let mut out = BufWriter::with_capacity(1024, File::create(path)?);
    let mut state = 0x2545F491u32;
    let mut clock = 8 * 3600;
    for i in 0..lines {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        clock += state % 7;
        let service = services[(state >> 8) as usize % services.len()];
        let level = match state >> 16 & 31 {
            0 => Level::Error,
            1..=3 => Level::Warn,
            4..=19 => Level::Info,
            _ => Level::Debug,
        };
        let message = match level {
            Level::Error => format!("request {i} failed with code {}", 500 + state % 4),
            Level::Warn => format!("slow answer: {} ms", 900 + state % 3000),
            Level::Info => format!("request {i} done in {} ms", state % 400),
            Level::Debug => format!("cache {} for key k{}", if state & 1 == 0 { "hit" } else { "miss" }, state % 97),
        };
        writeln!(out, "{:02}:{:02}:{:02} {} {service}: {message}", clock / 3600, clock / 60 % 60, clock % 60, level.name())?;
        if i == lines / 2 {
            out.write_all(b"this line is damaged\n\n")?;
        }
    }
    out.flush()?;
    out.get_ref().metadata().map(|m| m.len())
}

/// The last `count` lines, found by reading blocks backwards from the end.
fn tail(path: &Path, count: usize) -> io::Result<Vec<String>> {
    const BLOCK: u64 = 256;
    let mut file = File::open(path)?;
    let mut position = file.seek(SeekFrom::End(0))?;
    let mut collected: Vec<u8> = Vec::new();
    while position > 0 && collected.iter().filter(|&&b| b == b'\n').count() <= count {
        let step = BLOCK.min(position);
        position -= step;
        file.seek(SeekFrom::Start(position))?;
        let mut block = vec![0; step as usize];
        file.read_exact(&mut block)?;
        block.extend_from_slice(&collected);
        collected = block;
    }
    let text = String::from_utf8_lossy(&collected);
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(count)..].iter().map(|l| l.to_string()).collect())
}

/// Byte offset of every hundredth line, for jumping into the file.
fn build_index(path: &Path, every: usize) -> io::Result<Vec<u64>> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut offsets = Vec::new();
    let mut offset = 0u64;
    let mut line = String::new();
    let mut number = 0;
    loop {
        if number % every == 0 {
            offsets.push(offset);
        }
        line.clear();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            offsets.pop_if(|last| *last == offset);
            return Ok(offsets);
        }
        offset += read as u64;
        number += 1;
    }
}

fn rotate(path: &Path, max_bytes: u64) -> io::Result<Vec<PathBuf>> {
    let reader = BufReader::new(File::open(path)?);
    let mut parts = Vec::new();
    let mut current: Option<(BufWriter<File>, u64)> = None;
    for line in reader.lines() {
        let line = line?;
        if current.as_ref().is_none_or(|(_, written)| written + line.len() as u64 + 1 > max_bytes) {
            if let Some((mut done, _)) = current.take() {
                done.flush()?;
            }
            let part = path.with_extension(format!("{}.log", parts.len() + 1));
            current = Some((BufWriter::new(File::create(&part)?), 0));
            parts.push(part);
        }
        let (writer, written) = current.as_mut().unwrap();
        writeln!(writer, "{line}")?;
        *written += line.len() as u64 + 1;
    }
    Ok(parts)
}

fn main() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("o3_logtail_{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let path = dir.join("service.log");
    let size = write_log(&path, 1500)?;
    println!("wrote {size} bytes");

    let mut per_level: BTreeMap<Level, usize> = BTreeMap::new();
    let mut per_service: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut bad_lines = Vec::new();
    let mut slowest = (0u32, String::new());
    let mut first_last: Option<(u32, u32)> = None;
    for (number, line) in BufReader::new(File::open(&path)?).lines().enumerate() {
        let line = line?;
        let Some(record) = Record::parse(&line) else {
            bad_lines.push((number + 1, line));
            continue;
        };
        *per_level.entry(record.level).or_insert(0) += 1;
        let service = per_service.entry(record.service.to_string()).or_default();
        service.0 += 1;
        service.1 += usize::from(record.level >= Level::Warn);
        if let Some(ms) = record.message.strip_prefix("slow answer: ").and_then(|m| m.strip_suffix(" ms")) {
            let ms: u32 = ms.parse().expect("the writer wrote a number");
            if ms > slowest.0 {
                slowest = (ms, format!("line {}: {}", number + 1, record.service));
            }
        }
        first_last = Some((first_last.map_or(record.seconds, |(first, _)| first), record.seconds));
    }
    for level in Level::ALL {
        let count = per_level.get(&level).copied().unwrap_or(0);
        println!("{:<5} {count:>4} {}", level.name(), "#".repeat(count / 25));
    }
    for (service, (total, problems)) in &per_service {
        println!("{service:<5} {total:>4} lines, {problems:>3} warnings or errors ({:.1}%)", *problems as f64 * 100.0 / *total as f64);
    }
    println!("lines that are no records: {bad_lines:?}");
    println!("slowest answer: {} ms ({})", slowest.0, slowest.1);
    let (first, last) = first_last.unwrap();
    println!("covers {} minutes, from {:02}:{:02} to {:02}:{:02}", (last - first) / 60, first / 3600, first / 60 % 60, last / 3600, last / 60 % 60);

    println!("-- tail");
    for line in tail(&path, 3)? {
        println!("{line}");
    }
    println!("tail of more lines than there are: {}", tail(&path, 100_000)?.len());

    let index = build_index(&path, 100)?;
    println!("-- index of {} entries; line 1001 starts at byte {}", index.len(), index[10]);
    let mut file = File::open(&path)?;
    file.seek(SeekFrom::Start(index[10]))?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    println!("{}", line.trim_end());
    let rest = reader.lines().count();
    println!("{rest} lines follow it");

    let parts = rotate(&path, 16 * 1024)?;
    let mut total = 0;
    for part in &parts {
        let length = fs::metadata(part)?.len();
        total += length;
        println!("{:<16} {length:>6} bytes, {} lines", part.file_name().unwrap().to_string_lossy(), fs::read_to_string(part)?.lines().count());
    }
    assert_eq!(total, size, "the parts together are the whole file");
    let errors: Vec<String> = fs::read_to_string(&parts[0])?.lines().filter(|l| l.contains(" ERROR ")).take(2).map(str::to_owned).collect();
    println!("{errors:#?}");
    fs::remove_dir_all(&dir)?;
    Ok(())
}
