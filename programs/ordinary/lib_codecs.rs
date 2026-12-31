use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt::{self, Write as _};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(data: &[u8]) -> String {
    data.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        let mut out = [b'='; 4];
        for (i, o) in out.iter_mut().enumerate().take(c.len() + 1) { *o = B64[(n >> (18 - 6 * i) & 63) as usize]; }
        out
    }).map(char::from).collect()
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum DecodeError { Length(usize), Byte { at: usize, byte: u8 } }
fn unbase64(s: &str) -> Result<Vec<u8>, DecodeError> {
    let b = s.as_bytes();
    if b.len() % 4 != 0 { return Err(DecodeError::Length(b.len())) }
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for (i, c) in b.chunks_exact(4).enumerate() {
        let pad = c.iter().rev().take_while(|&&x| x == b'=').count();
        let n = c[..4 - pad].iter().enumerate().try_fold(0u32, |n, (k, &x)| B64.iter().position(|&y| y == x).map(|p| n << 6 | p as u32).ok_or(DecodeError::Byte { at: i * 4 + k, byte: x }))? << (6 * pad);
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad.min(2)]);
    }
    Ok(out)
}
const CRC: [u32; 256] = { let mut t = [0; 256]; let mut i = 0; while i < 256 { let mut c = i as u32; let mut k = 0; while k < 8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ c >> 1 } else { c >> 1 }; k += 1; } t[i] = c; i += 1; } t };
fn crc32(data: impl AsRef<[u8]>) -> u32 { !data.as_ref().iter().fold(!0, |c, b| CRC[((c ^ *b as u32) & 0xff) as usize] ^ c >> 8) }
fn adler(data: &[u8]) -> u32 { let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), &x| { let a = (a + u32::from(x)) % 65521; (a, (a + b) % 65521) }); b << 16 | a }
fn rle(s: &str) -> String { let mut out = String::new(); let mut it = s.chars().peekable(); while let Some(c) = it.next() { let mut n = 1; while it.next_if_eq(&c).is_some() { n += 1 } if n > 1 { let _ = write!(out, "{n}"); } out.push(c); } out }
fn unrle(s: &str) -> String { let mut n = 0; s.chars().fold(String::new(), |mut out, c| { match c.to_digit(10) { Some(d) => n = n * 10 + d as usize, None => { out.extend(std::iter::repeat(c).take(n.max(1))); n = 0; } } out }) }
fn varint(mut n: u64, out: &mut Vec<u8>) { while n >= 0x80 { out.push(n as u8 | 0x80); n >>= 7; } out.push(n as u8) }
fn read_varint(b: &mut &[u8]) -> Option<u64> { let mut n = 0u64; for shift in (0..).step_by(7) { let (&x, rest) = b.split_first()?; *b = rest; n |= u64::from(x & 0x7f).checked_shl(shift)?; if x & 0x80 == 0 { return Some(n) } } None }
const fn zigzag(n: i64) -> u64 { (n << 1 ^ n >> 63) as u64 }
const fn unzigzag(n: u64) -> i64 { (n >> 1) as i64 ^ -((n & 1) as i64) }

#[derive(Debug)]
enum Tree { Leaf(u8), Fork(Box<Tree>, Box<Tree>) }
impl Tree {
    fn build(data: &[u8]) -> Option<Tree> {
        let mut count = [0usize; 256];
        data.iter().for_each(|&b| count[b as usize] += 1);
        let mut trees: Vec<Option<Tree>> = Vec::new();
        let mut heap: BinaryHeap<Reverse<(usize, usize)>> = count.iter().enumerate().filter(|(_, n)| **n > 0).map(|(b, &n)| { trees.push(Some(Tree::Leaf(b as u8))); Reverse((n, trees.len() - 1)) }).collect();
        while heap.len() > 1 {
            let (Reverse((n, a)), Reverse((m, b))) = (heap.pop()?, heap.pop()?);
            let fork = Tree::Fork(trees[a].take()?.into(), trees[b].take()?.into());
            trees.push(Some(fork));
            heap.push(Reverse((n + m, trees.len() - 1)));
        }
        trees.pop()?
    }
    fn codes(&self, prefix: &mut Vec<bool>, out: &mut BTreeMap<u8, Vec<bool>>) { match self { Tree::Leaf(b) => { out.insert(*b, if prefix.is_empty() { vec![false] } else { prefix.clone() }); } Tree::Fork(a, b) => for (bit, t) in [(false, a), (true, b)] { prefix.push(bit); t.codes(prefix, out); prefix.pop(); } } }
    fn decode<'t>(&'t self, bits: &'t Bits) -> impl Iterator<Item = u8> + 't { let mut it = bits.iter(); std::iter::from_fn(move || { let mut at = self; loop { match at { Tree::Leaf(b) => { if std::ptr::eq(at, self) { it.next()?; } return Some(*b) } Tree::Fork(a, b) => at = if it.next()? { b } else { a } } } }) }
}
#[derive(Default, Clone)]
struct Bits { bytes: Vec<u8>, len: usize }
impl Bits { fn push(&mut self, b: bool) { if self.len % 8 == 0 { self.bytes.push(0) } if b { *self.bytes.last_mut().unwrap() |= 0x80 >> (self.len % 8) } self.len += 1; } fn iter(&self) -> impl Iterator<Item = bool> + '_ { (0..self.len).map(|i| self.bytes[i / 8] & 0x80 >> (i % 8) != 0) } }
impl Extend<bool> for Bits { fn extend<I: IntoIterator<Item = bool>>(&mut self, it: I) { it.into_iter().for_each(|b| self.push(b)) } }
impl fmt::Binary for Bits { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, b) in self.iter().enumerate() { if f.alternate() && i > 0 && i % 8 == 0 { f.write_char('_')? } f.write_char(if b { '1' } else { '0' })? } Ok(()) } }
struct Dump<'a>(&'a [u8]);
impl fmt::Display for Dump<'_> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, row) in self.0.chunks(16).enumerate() { let hex: String = row.iter().map(|b| format!("{b:02x} ")).collect(); writeln!(f, "{:08x}  {hex:<48} |{}|", i * 16, row.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect::<String>())? } Ok(()) } }

fn main() {
    for s in ["", "f", "fo", "foo", "foob", "Grüße ✓"] { let e = base64(s.as_bytes()); println!("{s:?} {e} {}", unbase64(&e).map(|b| String::from_utf8(b).unwrap() == s).unwrap_or(false)); }
    println!("{:?} {:?} {:?}", unbase64("abc"), unbase64("ab*d"), unbase64("ab=d"));
    println!("{:08x} {:#010x} {:08X} {}", crc32("123456789"), crc32(vec![0u8; 32]), adler(b"Wikipedia"), crc32([]));
    let s = "WWWWWWWWWWWWBWWWWAAé"; println!("{} {}", rle(s), unrle(&rle(s)) == s);
    let nums = [0, -1, 1, 63, -64, 300, i64::MIN, i64::MAX]; let mut b = vec![]; for n in nums { varint(zigzag(n), &mut b) } println!("{b:02x?} {}", b.len());
    let mut r = &b[..]; let back: Vec<i64> = std::iter::from_fn(|| read_varint(&mut r)).map(unzigzag).collect(); println!("{} {:?}", back == nums, read_varint(&mut &[0x80u8, 0x80][..]));
    let text = b"she sells sea shells by the sea shore"; let tree = Tree::build(text).unwrap(); let mut codes = BTreeMap::new(); tree.codes(&mut vec![], &mut codes);
    let mut bits = Bits::default(); for b in text { bits.extend(codes[b].iter().copied()) } println!("{} bits of {}: {bits:#b}", bits.len, text.len() * 8);
    println!("{} {:?}", tree.decode(&bits).eq(text.iter().copied()), codes.iter().min_by_key(|(b, c)| (c.len(), **b)).map(|(b, c)| (*b as char, c.len())));
    let one = Tree::build(b"aaaa").unwrap(); let mut o = Bits::default(); o.extend([false; 4]); println!("{:?} {:?} {}", one, one.decode(&o).collect::<Vec<_>>(), Tree::build(&[]).is_none());
    print!("{}", Dump("Tovi läuft!\n\0\x7f and more".as_bytes()));
    println!("{:?} {:?}", u16::from_str_radix("ff", 16), "0b1011".strip_prefix("0b").map(|b| u8::from_str_radix(b, 2)));
    let x = 0b1011_0000u8; println!("{} {} {} {:#x} {:?}", x.count_ones(), x.leading_zeros(), x.trailing_zeros(), 0x1234_5678u32.swap_bytes(), 258u16.to_be_bytes()); println!("{:e} {:?} {}", 1234.5f64, f32::from_bits(0x4048_f5c3), (0.1f64 + 0.2).to_bits());
}
