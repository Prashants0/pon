//! LZSS compression with a bit writer and reader, checked by a round trip.
use std::collections::HashMap;
use std::io::{self, Read, Write};

const WINDOW: usize = 4096;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 18;

struct BitWriter<W: Write> {
    inner: W,
    current: u8,
    used: u8,
    written: u64,
}

impl<W: Write> BitWriter<W> {
    fn new(inner: W) -> Self {
        BitWriter { inner, current: 0, used: 0, written: 0 }
    }

    fn bit(&mut self, bit: bool) -> io::Result<()> {
        self.current = self.current << 1 | bit as u8;
        self.used += 1;
        if self.used == 8 {
            self.inner.write_all(&[self.current])?;
            self.written += 1;
            self.current = 0;
            self.used = 0;
        }
        Ok(())
    }

    fn bits(&mut self, value: u32, count: u8) -> io::Result<()> {
        for shift in (0..count).rev() {
            self.bit(value >> shift & 1 == 1)?;
        }
        Ok(())
    }

    fn finish(mut self) -> io::Result<(W, u64)> {
        while self.used != 0 {
            self.bit(false)?;
        }
        self.inner.flush()?;
        Ok((self.inner, self.written))
    }
}

struct BitReader<R> {
    bytes: io::Bytes<R>,
    current: u8,
    left: u8,
}

impl<R: Read> BitReader<R> {
    fn new(reader: R) -> Self {
        BitReader { bytes: reader.bytes(), current: 0, left: 0 }
    }

    fn bit(&mut self) -> io::Result<bool> {
        if self.left == 0 {
            self.current = self
                .bytes
                .next()
                .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "compressed data ends early"))??;
            self.left = 8;
        }
        self.left -= 1;
        Ok(self.current >> self.left & 1 == 1)
    }

    fn bits(&mut self, count: u8) -> io::Result<u32> {
        let mut value = 0;
        for _ in 0..count {
            value = value << 1 | u32::from(self.bit()?);
        }
        Ok(value)
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Stats {
    literals: usize,
    matches: usize,
    longest: usize,
}

/// Finds the longest earlier match with a hash chain over three-byte prefixes.
struct Matcher<'a> {
    data: &'a [u8],
    heads: HashMap<[u8; 3], usize>,
    previous: Vec<usize>,
}

impl<'a> Matcher<'a> {
    fn new(data: &'a [u8]) -> Self {
        Matcher { data, heads: HashMap::new(), previous: vec![usize::MAX; data.len()] }
    }

    fn insert(&mut self, pos: usize) {
        if let Some(key) = self.data.get(pos..pos + 3) {
            let key: [u8; 3] = key.try_into().unwrap();
            if let Some(old) = self.heads.insert(key, pos) {
                self.previous[pos] = old;
            }
        }
    }

    fn longest(&self, pos: usize) -> Option<(usize, usize)> {
        let key: [u8; 3] = self.data.get(pos..pos + 3)?.try_into().ok()?;
        let mut candidate = *self.heads.get(&key)?;
        let mut best: Option<(usize, usize)> = None;
        let mut tries = 32;
        while candidate != usize::MAX && pos - candidate <= WINDOW - 1 && tries > 0 {
            let length = self.data[candidate..]
                .iter()
                .zip(&self.data[pos..])
                .take(MAX_MATCH)
                .take_while(|(a, b)| a == b)
                .count();
            if length >= MIN_MATCH && best.is_none_or(|(_, len)| length > len) {
                best = Some((pos - candidate, length));
            }
            candidate = self.previous[candidate];
            tries -= 1;
        }
        best
    }
}

fn compress(data: &[u8]) -> io::Result<(Vec<u8>, Stats)> {
    let mut out = BitWriter::new(Vec::new());
    out.bits(data.len() as u32, 32)?;
    let mut matcher = Matcher::new(data);
    let mut stats = Stats::default();
    let mut pos = 0;
    while pos < data.len() {
        let step = match matcher.longest(pos) {
            Some((distance, length)) => {
                out.bit(true)?;
                out.bits(distance as u32, 12)?;
                out.bits((length - MIN_MATCH) as u32, 4)?;
                stats.matches += 1;
                stats.longest = stats.longest.max(length);
                length
            }
            None => {
                out.bit(false)?;
                out.bits(data[pos].into(), 8)?;
                stats.literals += 1;
                1
            }
        };
        for p in pos..pos + step {
            matcher.insert(p);
        }
        pos += step;
    }
    let (bytes, written) = out.finish()?;
    debug_assert_eq!(bytes.len() as u64, written);
    Ok((bytes, stats))
}

fn decompress(packed: &[u8]) -> io::Result<Vec<u8>> {
    let mut input = BitReader::new(packed);
    let length = input.bits(32)? as usize;
    let mut out = Vec::with_capacity(length.min(1 << 20));
    while out.len() < length {
        if input.bit()? {
            let distance = input.bits(12)? as usize;
            let count = input.bits(4)? as usize + MIN_MATCH;
            if distance == 0 || distance > out.len() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("distance {distance} at {}", out.len())));
            }
            let start = out.len() - distance;
            // Byte by byte, because the copy may overlap what it writes.
            for i in start..start + count {
                out.push(out[i]);
            }
        } else {
            out.push(input.bits(8)? as u8);
        }
    }
    out.truncate(length);
    Ok(out)
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
}

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    let mut rng = Lcg(42);
    let words = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta"];
    let mut text = String::new();
    for i in 0..600 {
        text.push_str(words[rng.next() as usize % words.len()]);
        text.push(if i % 11 == 10 { '\n' } else { ' ' });
    }
    let noise: Vec<u8> = (0..3000).map(|_| rng.next() as u8).collect();
    let mut log = Vec::new();
    for i in 0..200 {
        writeln!(log, "2026-01-{:02} INFO request id={} took {}ms", i % 28 + 1, 1000 + i, rng.next() % 90).unwrap();
    }
    vec![
        ("empty", vec![]),
        ("one byte", vec![b'x']),
        ("zeros", vec![0; 5000]),
        ("abab", b"ab".repeat(700)),
        ("words", text.into_bytes()),
        ("log", log),
        ("noise", noise),
    ]
}

fn main() -> io::Result<()> {
    println!("{:<9} {:>6} {:>6} {:>7} {:>8} {:>7} {:>7}", "name", "size", "packed", "ratio", "literals", "matches", "longest");
    let mut total = (0usize, 0usize);
    for (name, data) in samples() {
        let (packed, stats) = compress(&data)?;
        let back = decompress(&packed)?;
        assert!(back == data, "{name}: round trip failed");
        let ratio = if data.is_empty() { f64::NAN } else { packed.len() as f64 * 100.0 / data.len() as f64 };
        println!(
            "{name:<9} {:>6} {:>6} {ratio:>6.1}% {:>8} {:>7} {:>7}",
            data.len(),
            packed.len(),
            stats.literals,
            stats.matches,
            stats.longest
        );
        total.0 += data.len();
        total.1 += packed.len();
    }
    println!("total {} -> {} bytes", total.0, total.1);

    let (mut packed, _) = compress(b"hello hello hello hello")?;
    println!("packed: {packed:02x?}");
    packed.truncate(packed.len() - 3);
    match decompress(&packed) {
        Ok(data) => println!("cut data still decodes: {:?}", String::from_utf8_lossy(&data)),
        Err(e) => println!("cut data: {e} ({:?})", e.kind()),
    }
    let bad = [0, 0, 0, 9, 0b1000_0000, 0b0010_1000, 0];
    let err = decompress(&bad).unwrap_err();
    println!("bad distance: {err}");
    decompress(&[0, 0, 1])?;
    println!("not reached");
    Ok(())
}
