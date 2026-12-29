//! LZ77 with hash chains, followed by canonical Huffman codes; with a container format and checksum.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::error::Error;
use std::fmt;
use std::io::{self, Write};
use std::marker::PhantomData;

const WINDOW: usize = 1 << 15;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const END: u16 = 256;
const MAGIC: [u8; 4] = *b"LZH1";

// ----------------------------------------------------------------- errors ---

#[derive(Debug)]
pub enum CodecError {
    BadMagic([u8; 4]),
    Truncated { at_bit: u64 },
    BadCode,
    BadDistance { distance: usize, available: usize },
    Checksum { expected: u32, found: u32 },
    Io(io::Error),
    Short,
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::BadMagic(m) => write!(f, "not an archive (starts with [{:02x}, {:02x}, {:02x}, {:02x}])", m[0], m[1], m[2], m[3]),
            CodecError::Truncated { at_bit } => write!(f, "data ends at bit {at_bit}"),
            CodecError::BadCode => write!(f, "invalid code"),
            CodecError::BadDistance { distance, available } => {
                write!(f, "distance {distance} reaches before the start ({available} bytes)")
            }
            CodecError::Checksum { expected, found } => {
                write!(f, "checksum {found:08x} instead of {expected:08X}")
            }
            CodecError::Io(e) => write!(f, "i/o: {e}"),
            CodecError::Short => write!(f, "i/o: failed to fill whole buffer (has a source)"),
        }
    }
}

impl Error for CodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        if let CodecError::Io(e) = self { Some(e) } else { None }
    }
}

impl From<io::Error> for CodecError {
    fn from(e: io::Error) -> Self {
        CodecError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, CodecError>;

// ------------------------------------------------------------------- bits ---

#[derive(Default)]
struct BitWriter {
    out: Vec<u8>,
    hold: u64,
    count: u32,
    total: u64,
}

impl BitWriter {
    fn new(out: Vec<u8>) -> Self {
        BitWriter { out, hold: 0, count: 0, total: 0 }
    }

    fn bits(&mut self, value: u32, n: u32) -> io::Result<()> {
        assert!(n <= 32 && (n == 32 || value >> n == 0), "{value} does not fit into {n} bits");
        self.hold |= u64::from(value) << self.count;
        self.count += n;
        self.total += u64::from(n);
        while self.count >= 8 {
            self.out.push(self.hold as u8);
            self.hold >>= 8;
            self.count -= 8;
        }
        Ok(())
    }

    fn finish(mut self) -> io::Result<Vec<u8>> {
        if self.count > 0 {
            self.out.push(self.hold as u8);
        }
        Ok(self.out)
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    pos: u64,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        BitReader { bytes, pos: 0 }
    }

    #[inline]
    fn bit(&mut self) -> Result<u32> {
        let byte = *self.bytes.get((self.pos >> 3) as usize).ok_or(CodecError::Truncated { at_bit: self.pos })?;
        let bit = byte >> (self.pos & 7) & 1;
        self.pos += 1;
        Ok(bit as u32)
    }

    fn bits(&mut self, n: u32) -> Result<u32> {
        (0..n).try_fold(0, |acc, i| Ok(acc | self.bit()? << i))
    }
}

// ---------------------------------------------------------------- huffman ---

/// Marks which alphabet a code belongs to, so that tables cannot be mixed up.
trait Alphabet {
    fn size() -> usize;
    fn name() -> &'static str;
}

#[derive(Debug, Clone, Copy)]
struct Literals;
#[derive(Debug, Clone, Copy)]
struct Distances;

impl Alphabet for Literals {
    fn size() -> usize {
        286
    }

    fn name() -> &'static str {
        "literals"
    }
}

impl Alphabet for Distances {
    fn size() -> usize {
        30
    }

    fn name() -> &'static str {
        "distances"
    }
}

const MAX_BITS: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum HuffNode {
    Leaf(u16),
    Inner(Box<HuffNode>, Box<HuffNode>),
}

impl HuffNode {
    fn depths(&self, depth: u8, out: &mut [u8]) {
        match self {
            HuffNode::Leaf(s) => out[*s as usize] = depth.max(1),
            HuffNode::Inner(a, b) => {
                a.depths(depth + 1, out);
                b.depths(depth + 1, out);
            }
        }
    }
}

#[derive(Clone)]
struct Code<A: Alphabet> {
    lengths: Vec<u8>,
    codes: Vec<u16>,
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
    alphabet: PhantomData<A>,
}

impl<A: Alphabet> Code<A> {
    fn from_frequencies(freq: &[u32]) -> Self {
        assert_eq!(freq.len(), A::size(), "alphabet {}", A::name());
        let mut freq = freq.to_vec();
        loop {
            let mut heap: BinaryHeap<Reverse<(u32, u16, HuffNode)>> = freq
                .iter()
                .enumerate()
                .filter(|&(_, &f)| f > 0)
                .map(|(s, &f)| Reverse((f, s as u16, HuffNode::Leaf(s as u16))))
                .collect();
            let mut lengths = vec![0u8; A::size()];
            while heap.len() > 1 {
                let (Some(Reverse((f1, s1, a))), Some(Reverse((f2, s2, b)))) = (heap.pop(), heap.pop()) else {
                    unreachable!("two are left")
                };
                heap.push(Reverse((f1 + f2, s1.min(s2), HuffNode::Inner(Box::new(a), Box::new(b)))));
            }
            if let Some(Reverse((_, _, root))) = heap.pop() {
                root.depths(0, &mut lengths);
            }
            if lengths.iter().all(|&l| l as usize <= MAX_BITS) {
                return Self::from_lengths(lengths);
            }
            // Too deep: flatten the distribution and try again.
            freq.iter_mut().filter(|f| **f > 0).for_each(|f| *f = *f / 2 + 1);
        }
    }

    fn from_lengths(lengths: Vec<u8>) -> Self {
        let mut counts = [0u16; MAX_BITS + 1];
        for &l in &lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut next = [0u16; MAX_BITS + 2];
        for bits in 1..=MAX_BITS {
            next[bits + 1] = (next[bits] + counts[bits]) << 1;
        }
        let mut codes = vec![0; lengths.len()];
        for (code, &l) in codes.iter_mut().zip(&lengths) {
            if l > 0 {
                let c = next[l as usize];
                next[l as usize] += 1;
                *code = c.reverse_bits() >> (16 - u32::from(l));
            }
        }
        let mut symbols: Vec<u16> = (0..lengths.len() as u16).filter(|&s| lengths[s as usize] > 0).collect();
        symbols.sort_by_key(|&s| (lengths[s as usize], s));
        Code { lengths, codes, counts, symbols, alphabet: PhantomData }
    }

    fn write(&self, w: &mut BitWriter, symbol: u16) -> io::Result<()> {
        let s = usize::from(symbol);
        w.bits(self.codes[s].into(), self.lengths[s].into())
    }

    fn read(&self, r: &mut BitReader) -> Result<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for &count in &self.counts[1..] {
            code |= r.bit()? as i32;
            let count = i32::from(count);
            if code - count < first {
                return Ok(self.symbols[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(CodecError::BadCode)
    }

    /// Run-length coding of the lengths: 4 bits, and for zero a 5 bit repeat count.
    fn save(&self, w: &mut BitWriter) -> io::Result<()> {
        let mut i = 0;
        while i < self.lengths.len() {
            let l = self.lengths[i];
            w.bits(l.into(), 4)?;
            if l == 0 {
                let run = self.lengths[i..].iter().take(32).take_while(|l| **l == 0).count();
                w.bits(run as u32 - 1, 5)?;
                i += run;
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    fn load(r: &mut BitReader) -> Result<Self> {
        let mut lengths = Vec::with_capacity(A::size());
        while lengths.len() < A::size() {
            match r.bits(4)? {
                0 => {
                    let run = r.bits(5)? as usize + 1;
                    lengths.resize(lengths.len() + run, 0);
                }
                l => lengths.push(l as u8),
            }
        }
        if lengths.len() > A::size() {
            return Err(CodecError::BadCode);
        }
        Ok(Self::from_lengths(lengths))
    }
}

// ------------------------------------------------------------------- lz77 ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Literal(u8),
    Match { length: u16, distance: u16 },
}

#[derive(Debug, Clone, Copy)]
struct Level {
    chain: usize,
    lazy: bool,
    good: usize,
}

impl Level {
    const FAST: Level = Level { chain: 4, lazy: false, good: 16 };
    const BEST: Level = Level { chain: 256, lazy: true, good: 128 };
}

struct Matcher<'a> {
    data: &'a [u8],
    head: Vec<i32>,
    prev: Vec<i32>,
    level: Level,
}

impl<'a> Matcher<'a> {
    const HASH_BITS: u32 = 13;

    fn new(data: &'a [u8], level: Level) -> Self {
        Matcher { data, head: vec![-1; 1 << Self::HASH_BITS], prev: vec![-1; data.len()], level }
    }

    fn hash(&self, at: usize) -> Option<usize> {
        let &[a, b, c] = self.data.get(at..at + MIN_MATCH)? else { return None };
        let v = u32::from_le_bytes([a, b, c, 0]);
        Some((v.wrapping_mul(0x9E37_79B1) >> (32 - Self::HASH_BITS)) as usize)
    }

    fn insert(&mut self, at: usize) {
        if let Some(h) = self.hash(at) {
            self.prev[at] = std::mem::replace(&mut self.head[h], at as i32);
        }
    }

    fn longest(&self, at: usize) -> Option<(usize, usize)> {
        let mut candidate = self.head[self.hash(at)?];
        let limit = (self.data.len() - at).min(MAX_MATCH);
        let here = &self.data[at..at + limit];
        let mut best = (MIN_MATCH - 1, 0);
        for _ in 0..self.level.chain {
            let Ok(c) = usize::try_from(candidate) else { break };
            if at - c > WINDOW {
                break;
            }
            let there = &self.data[c..c + limit];
            if best.0 < limit && there[best.0] == here[best.0] {
                let length = here.iter().zip(there).take_while(|(a, b)| *a == *b).count();
                if length > best.0 {
                    best = (length, at - c);
                    if length >= self.level.good {
                        break;
                    }
                }
            }
            candidate = self.prev[c];
        }
        (best.1 > 0).then_some(best)
    }

    fn tokens(mut self) -> Vec<Token> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < self.data.len() {
            let found = self.longest(at);
            self.insert(at);
            let better_later =
                || self.level.lazy && found.is_some_and(|(n, _)| self.longest(at + 1).is_some_and(|(m, _)| m > n));
            match found {
                Some((length, distance)) if !better_later() => {
                    out.push(Token::Match { length: length as u16, distance: distance as u16 });
                    for i in at + 1..at + length {
                        self.insert(i);
                    }
                    at += length;
                }
                _ => {
                    out.push(Token::Literal(self.data[at]));
                    at += 1;
                }
            }
        }
        out
    }
}

/// Base values and extra bits, built once per use like the tables in RFC 1951.
fn buckets<const N: usize>(start: u32, plain: usize, step: usize) -> [(u32, u32); N] {
    let mut out = [(0, 0); N];
    let mut base = start;
    for (i, slot) in out.iter_mut().enumerate() {
        let extra = if i < plain { 0 } else { ((i - plain) / step) as u32 };
        *slot = (base, extra);
        base += 1 << extra;
    }
    out
}

struct Tables {
    lengths: [(u32, u32); 29],
    distances: [(u32, u32); 30],
}

impl Tables {
    fn new() -> Tables {
        Tables { lengths: buckets(3, 4, 4), distances: buckets(1, 2, 2) }
    }

    fn split(table: &[(u32, u32)], value: u32) -> (u16, u32, u32) {
        let i = table.partition_point(|&(base, _)| base <= value) - 1;
        (i as u16, value - table[i].0, table[i].1)
    }
}

// -------------------------------------------------------------- container ---

fn crc32(bytes: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|i| {
        (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 })
    });
    !bytes.iter().fold(!0u32, |c, b| table[((c ^ u32::from(*b)) & 0xFF) as usize] ^ (c >> 8))
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stats {
    literals: usize,
    matches: usize,
    copied: usize,
    longest: usize,
    blocks: usize,
}

const BLOCK: usize = 1 << 14;

pub fn compress(data: &[u8], level: Level2) -> Result<(Vec<u8>, Stats)> {
    let level = match level {
        Level2::Fast => Level::FAST,
        Level2::Best => Level::BEST,
    };
    let tokens = Matcher::new(data, level).tokens();
    let tables = Tables::new();
    let mut stats = Stats::default();
    let mut out = Vec::from(MAGIC);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&crc32(data).to_le_bytes());
    let mut w = BitWriter::new(out);
    let mut blocks = tokens.chunks(BLOCK).peekable();
    while let Some(block) = blocks.next() {
        stats.blocks += 1;
        let mut lit = [0u32; 286];
        let mut dist = [0u32; 30];
        for t in block {
            match *t {
                Token::Literal(b) => lit[b as usize] += 1,
                Token::Match { length, distance } => {
                    lit[257 + Tables::split(&tables.lengths, length.into()).0 as usize] += 1;
                    dist[Tables::split(&tables.distances, distance.into()).0 as usize] += 1;
                }
            }
        }
        lit[END as usize] = 1;
        let lit = Code::<Literals>::from_frequencies(&lit);
        let dist = Code::<Distances>::from_frequencies(&dist);
        w.bits(u32::from(blocks.peek().is_none()), 1)?;
        lit.save(&mut w)?;
        dist.save(&mut w)?;
        for t in block {
            match *t {
                Token::Literal(b) => {
                    stats.literals += 1;
                    lit.write(&mut w, b.into())?;
                }
                Token::Match { length, distance } => {
                    stats.matches += 1;
                    stats.copied += length as usize;
                    stats.longest = stats.longest.max(length.into());
                    let (s, rest, extra) = Tables::split(&tables.lengths, length.into());
                    lit.write(&mut w, 257 + s)?;
                    w.bits(rest, extra)?;
                    let (s, rest, extra) = Tables::split(&tables.distances, distance.into());
                    dist.write(&mut w, s)?;
                    w.bits(rest, extra)?;
                }
            }
        }
        lit.write(&mut w, END)?;
    }
    Ok((w.finish()?, stats))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level2 {
    Fast,
    Best,
}

fn take_word(input: &mut &[u8]) -> Result<[u8; 4]> {
    if input.len() < 4 {
        return Err(CodecError::Short);
    }
    let (word, rest) = input.split_at(4);
    *input = rest;
    Ok([word[0], word[1], word[2], word[3]])
}

pub fn decompress(mut input: &[u8]) -> Result<Vec<u8>> {
    let magic = take_word(&mut input)?;
    if magic != MAGIC {
        return Err(CodecError::BadMagic(magic));
    }
    let mut word = || -> Result<u32> { Ok(u32::from_le_bytes(take_word(&mut input)?)) };
    let (size, expected) = (word()? as usize, word()?);
    let body = input;
    let tables = Tables::new();
    let mut out: Vec<u8> = Vec::with_capacity(size.min(1 << 24));
    let mut r = BitReader::new(body);
    let mut last = size == 0;
    while !last {
        last = r.bits(1)? == 1;
        let lit: Code<Literals> = Code::load(&mut r)?;
        let dist: Code<Distances> = Code::load(&mut r)?;
        loop {
            match lit.read(&mut r)? {
                s @ 0..=255 => out.push(s as u8),
                END => break,
                s => {
                    let &(base, extra) = tables.lengths.get(s as usize - 257).ok_or(CodecError::BadCode)?;
                    let length = (base + r.bits(extra)?) as usize;
                    let (base, extra) = tables.distances[dist.read(&mut r)? as usize];
                    let distance = (base + r.bits(extra)?) as usize;
                    let Some(from) = out.len().checked_sub(distance) else {
                        return Err(CodecError::BadDistance { distance, available: out.len() });
                    };
                    for i in from..from + length {
                        out.push(out[i]);
                    }
                }
            }
        }
    }
    let found = crc32(&out);
    if found != expected {
        return Err(CodecError::Checksum { expected, found });
    }
    Ok(out)
}

// ------------------------------------------------------------------- demo ---

struct Noise(u32);

impl Iterator for Noise {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Some(self.0 >> 16)
    }
}

fn sample(kind: &str, n: usize) -> Vec<u8> {
    match kind {
        "zeros" => vec![0; n],
        "noise" => Noise(1).map(|x| x as u8).take(n).collect(),
        "text" => {
            let words = ["the ", "compressor ", "finds ", "repeated ", "words ", "and ", "numbers ", "42 ", "\n"];
            let mut noise = Noise(5);
            let mut out = Vec::new();
            while out.len() < n {
                out.extend(words[noise.next().unwrap_or(0) as usize % words.len()].bytes());
            }
            out.truncate(n);
            out
        }
        "ramp" => (0..n).map(|i| (i / 3 % 251) as u8).collect(),
        other => other.as_bytes().to_vec(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

fn line_lengths(data: &[u8]) -> Result<Vec<usize>> {
    let text = std::str::from_utf8(data).map_err(|_| CodecError::BadCode)?;
    Ok(text.lines().map(|line| line.trim_end().len()).collect())
}

fn main() -> std::result::Result<(), Box<dyn Error>> {
    let scale: usize = std::env::args().nth(1).map(|a| a.parse()).transpose()?.unwrap_or(2_000);
    println!("crc of 123456789: {:08x}", crc32(b"123456789"));
    for (kind, n) in [("", 0), ("a", 1), ("abcabcabcabcabcabc", 0), ("zeros", 10_000), ("noise", 3_000), ("text", scale), ("ramp", scale)] {
        let data = sample(kind, n);
        for level in [Level2::Fast, Level2::Best] {
            let (packed, stats) = compress(&data, level)?;
            let back = decompress(&packed[..])?;
            println!(
                "{:<20} {level:?}: {} -> {} bytes ({}), {} literals, {} matches up to {}, {} block(s)",
                format!("{:?}", kind),
                data.len(),
                packed.len(),
                if back == data { "ok" } else { "DIFFERENT" },
                stats.literals,
                stats.matches,
                stats.longest,
                stats.blocks,
            );
        }
    }
    let (packed, stats) = compress(b"to be or not to be, that is to be decided", Level2::Best)?;
    println!("{}\n{stats:?}", hex(&packed[12..]));

    let text = sample("text", 300);
    let lengths = line_lengths(&text)?;
    println!("{} lines, lengths {lengths:?}", lengths.len());

    let (good, _) = compress(&text, Level2::Fast)?;
    let mut flipped = good.clone();
    flipped[8] ^= 1;
    let mut magic = good.clone();
    magic[0] = b'X';
    for (name, bytes) in [("short", &good[..7]), ("magic", &magic), ("cut", &good[..good.len() - 9]), ("checksum", &flipped)] {
        match decompress(bytes) {
            Ok(d) => println!("{name}: {} bytes", d.len()),
            Err(e) => println!("{name}: {e}{}", if e.source().is_some() { " (has a source)" } else { "" }),
        }
    }
    io::stdout().lock().flush()?;
    Ok(())
}

fn round_trip(data: &[u8]) -> usize {
    let (packed, _) = compress(data, Level2::Best).unwrap();
    assert_eq!(decompress(&packed[..]).unwrap(), data);
    packed.len()
}

#[test]
fn round_trips() {
    for kind in ["", "x", "zeros", "noise", "text", "ramp"] {
        round_trip(&sample(kind, 5000));
    }
}

#[test]
fn compresses() {
    assert!(round_trip(&sample("zeros", 50_000)) < 300);
    assert!(round_trip(&sample("text", 20_000)) < 8_000);
}

#[test]
fn bits_round_trip() {
    let mut w = BitWriter::new(Vec::new());
    for (v, n) in [(5, 3), (0, 1), (0xABCD, 16), (1, 32)] {
        w.bits(v, n).unwrap();
    }
    assert_eq!(w.total, 52);
    let bytes = w.finish().unwrap();
    let mut r = BitReader::new(&bytes);
    assert_eq!([r.bits(3).unwrap(), r.bits(1).unwrap(), r.bits(16).unwrap(), r.bits(32).unwrap()], [5, 0, 0xABCD, 1]);
    assert!(r.bits(8).is_err());
}

#[test]
fn canonical_codes() {
    let mut freq = vec![0; Distances::size()];
    freq[..4].copy_from_slice(&[8, 4, 2, 2]);
    let c = Code::<Distances>::from_frequencies(&freq);
    assert_eq!(c.lengths[..5], [1, 2, 3, 3, 0]);
    assert_eq!(c.codes[..4], [0b0, 0b01, 0b011, 0b111]);
}

#[test]
fn tables_match_the_standard() {
    let t = Tables::new();
    assert_eq!(t.lengths[8], (11, 1));
    assert_eq!(t.distances[29], (24577, 13));
    assert_eq!(Tables::split(&t.distances, 1025), (20, 0, 9));
}
