//! Checksums and hashes written by hand: CRC-32, Adler-32, FNV-1a, SHA-256,
//! each as a streaming `Hasher`-like type that can take input in pieces.
use std::fmt::Write;

trait Digest {
    type Output: AsRef<[u8]>;
    const NAME: &'static str;

    fn new() -> Self;
    fn update(&mut self, data: &[u8]);
    fn finish(self) -> Self::Output;

    fn of(data: &[u8]) -> Self::Output
    where
        Self: Sized,
    {
        let mut d = Self::new();
        d.update(data);
        d.finish()
    }
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    let bytes = bytes.as_ref();
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(s, "{b:02x}").unwrap();
    }
    s
}

struct Crc32 {
    state: u32,
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = crc_table();

impl Digest for Crc32 {
    type Output = [u8; 4];
    const NAME: &'static str = "crc32";

    fn new() -> Self {
        Crc32 { state: !0 }
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.state = CRC_TABLE[((self.state ^ byte as u32) & 0xff) as usize] ^ (self.state >> 8);
        }
    }

    fn finish(self) -> [u8; 4] {
        (!self.state).to_be_bytes()
    }
}

struct Adler32 {
    a: u32,
    b: u32,
}

impl Digest for Adler32 {
    type Output = [u8; 4];
    const NAME: &'static str = "adler32";

    fn new() -> Self {
        Adler32 { a: 1, b: 0 }
    }

    fn update(&mut self, data: &[u8]) {
        const MOD: u32 = 65_521;
        // 5552 is the largest count of bytes for which `b` cannot overflow.
        for chunk in data.chunks(5552) {
            for &byte in chunk {
                self.a += u32::from(byte);
                self.b += self.a;
            }
            self.a %= MOD;
            self.b %= MOD;
        }
    }

    fn finish(self) -> [u8; 4] {
        (self.b << 16 | self.a).to_be_bytes()
    }
}

struct Fnv1a(u64);

impl Digest for Fnv1a {
    type Output = [u8; 8];
    const NAME: &'static str = "fnv1a-64";

    fn new() -> Self {
        Fnv1a(0xcbf2_9ce4_8422_2325)
    }

    fn update(&mut self, data: &[u8]) {
        self.0 = data.iter().fold(self.0, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    }

    fn finish(self) -> [u8; 8] {
        self.0.to_be_bytes()
    }
}

struct Sha256 {
    h: [u32; 8],
    buffer: [u8; 64],
    filled: usize,
    length: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (state, add) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *state = state.wrapping_add(add);
        }
    }
}

impl Digest for Sha256 {
    type Output = [u8; 32];
    const NAME: &'static str = "sha256";

    fn new() -> Self {
        Sha256 {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buffer: [0; 64],
            filled: 0,
            length: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length += data.len() as u64;
        while !data.is_empty() {
            let take = (64 - self.filled).min(data.len());
            self.buffer[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.filled = 0;
            }
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = self.length * 8;
        self.update(&[0x80]);
        while self.filled != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut out = [0u8; 32];
        for (chunk, word) in out.chunks_exact_mut(4).zip(self.h) {
            chunk.copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// Feeds the data in pieces of the given sizes, to check that streaming agrees with one call.
fn in_pieces<D: Digest>(data: &[u8], sizes: &[usize]) -> D::Output {
    let mut digest = D::new();
    let mut rest = data;
    for &size in sizes.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (now, later) = rest.split_at(size.min(rest.len()));
        digest.update(now);
        rest = later;
    }
    digest.finish()
}

fn line<D: Digest>(label: &str, data: &[u8]) {
    let whole = D::of(data);
    let pieces = in_pieces::<D>(data, &[1, 7, 64, 3, 100]);
    assert_eq!(whole.as_ref(), pieces.as_ref(), "{} differs when fed in pieces", D::NAME);
    println!("{:>9}({label}) = {}", D::NAME, hex(whole));
}

fn main() {
    let million: Vec<u8> = std::iter::repeat_n(b'a', 1_000_000).collect();
    let pattern: Vec<u8> = (0u32..5000).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let inputs: [(&str, &[u8]); 5] = [
        ("empty", b""),
        ("abc", b"abc"),
        ("fox", b"The quick brown fox jumps over the lazy dog"),
        ("million a", &million),
        ("pattern", &pattern),
    ];
    for (label, data) in inputs {
        line::<Crc32>(label, data);
        line::<Adler32>(label, data);
        line::<Fnv1a>(label, data);
        line::<Sha256>(label, data);
    }
    assert_eq!(hex(Sha256::of(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(u32::from_be_bytes(Crc32::of(b"123456789")), 0xCBF43926);
    // A tiny proof of work: find a nonce whose hash starts with three zero nibbles.
    let found = (0u32..).find(|nonce| {
        let hash = Sha256::of(format!("block-{nonce}").as_bytes());
        hash[0] == 0 && hash[1] >> 4 == 0
    });
    let nonce = found.unwrap();
    println!("nonce {nonce}: {}", hex(Sha256::of(format!("block-{nonce}").as_bytes())));
    // Bucket spread of FNV over 16 buckets.
    let mut buckets = [0usize; 16];
    for i in 0..4000 {
        let h = u64::from_be_bytes(Fnv1a::of(format!("key{i}").as_bytes()));
        buckets[(h % 16) as usize] += 1;
    }
    let (min, max) = (buckets.iter().min().unwrap(), buckets.iter().max().unwrap());
    println!("fnv buckets: min {min} max {max} total {}", buckets.iter().sum::<usize>());
}
