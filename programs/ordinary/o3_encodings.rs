//! Byte encodings behind one trait: base64, hex, run-length and a chain of them.
use std::fmt::{self, Debug, Display};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    InvalidByte { index: usize, byte: u8 },
    InvalidLength(usize),
    Truncated,
    Inner(Box<DecodeError>, &'static str),
}

impl Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidByte { index, byte } => {
                write!(f, "invalid byte 0x{byte:02x} ({:?}) at {index}", *byte as char)
            }
            Self::InvalidLength(n) => write!(f, "invalid length {n}"),
            Self::Truncated => write!(f, "input ends too early"),
            Self::Inner(inner, name) => write!(f, "in {name}: {inner}"),
        }
    }
}

impl std::error::Error for DecodeError {}

pub trait Codec {
    fn name(&self) -> &'static str;
    fn encode(&self, input: &[u8]) -> Vec<u8>;
    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError>;

    fn round_trip(&self, input: &[u8]) -> bool {
        self.decode(&self.encode(input)).is_ok_and(|back| back == input)
    }

    fn then<C: Codec>(self, next: C) -> Chain<Self, C>
    where
        Self: Sized,
    {
        Chain { first: self, second: next }
    }
}

pub struct Hex {
    upper: bool,
}

impl Codec for Hex {
    fn name(&self) -> &'static str {
        "hex"
    }

    fn encode(&self, input: &[u8]) -> Vec<u8> {
        let digits: &[u8; 16] = if self.upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
        input.iter().flat_map(|&b| [digits[(b >> 4) as usize], digits[(b & 15) as usize]]).collect()
    }

    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError> {
        if input.len() % 2 != 0 {
            return Err(DecodeError::InvalidLength(input.len()));
        }
        let nibble = |index: usize| -> Result<u8, DecodeError> {
            let byte = input[index];
            (byte as char).to_digit(16).map(|d| d as u8).ok_or(DecodeError::InvalidByte { index, byte })
        };
        (0..input.len()).step_by(2).map(|i| Ok(nibble(i)? << 4 | nibble(i + 1)?)).collect()
    }
}

pub struct Base64 {
    alphabet: [u8; 64],
    reverse: [u8; 256],
    pad: bool,
}

impl Base64 {
    const STANDARD: &'static [u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn standard() -> Self {
        Self::with_alphabet(*Self::STANDARD, true)
    }

    pub fn url_safe() -> Self {
        let mut alphabet = *Self::STANDARD;
        alphabet[62] = b'-';
        alphabet[63] = b'_';
        Self::with_alphabet(alphabet, false)
    }

    fn with_alphabet(alphabet: [u8; 64], pad: bool) -> Self {
        let mut reverse = [0xffu8; 256];
        for (value, &symbol) in alphabet.iter().enumerate() {
            reverse[symbol as usize] = value as u8;
        }
        Base64 { alphabet, reverse, pad }
    }
}

impl Codec for Base64 {
    fn name(&self) -> &'static str {
        if self.pad { "base64" } else { "base64url" }
    }

    fn encode(&self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let mut group = [0u8; 3];
            group[..chunk.len()].copy_from_slice(chunk);
            let n = u32::from_be_bytes([0, group[0], group[1], group[2]]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(self.alphabet[(n >> (18 - 6 * i) & 63) as usize]);
                } else if self.pad {
                    out.push(b'=');
                }
            }
        }
        out
    }

    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError> {
        let body = match input {
            [rest @ .., b'=', b'='] | [rest @ .., b'='] if self.pad => rest,
            other => other,
        };
        if body.len() % 4 == 1 || (self.pad && input.len() % 4 != 0) {
            return Err(DecodeError::InvalidLength(input.len()));
        }
        let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
        let (mut acc, mut bits) = (0u32, 0u32);
        for (index, &byte) in body.iter().enumerate() {
            let value = self.reverse[byte as usize];
            if value == 0xff {
                return Err(DecodeError::InvalidByte { index, byte });
            }
            acc = acc << 6 | u32::from(value);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
        Ok(out)
    }
}

/// Run-length: (count, byte) pairs, counts up to 255.
pub struct RunLength;

impl Codec for RunLength {
    fn name(&self) -> &'static str {
        "rle"
    }

    fn encode(&self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut iter = input.iter().copied().peekable();
        while let Some(byte) = iter.next() {
            let mut count = 1u8;
            while count < u8::MAX && iter.next_if_eq(&byte).is_some() {
                count += 1;
            }
            out.extend_from_slice(&[count, byte]);
        }
        out
    }

    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError> {
        let (pairs, rest) = input.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(DecodeError::Truncated);
        }
        let mut out = Vec::new();
        for (i, &[count, byte]) in pairs.iter().enumerate() {
            if count == 0 {
                return Err(DecodeError::InvalidByte { index: i * 2, byte: 0 });
            }
            out.resize(out.len() + count as usize, byte);
        }
        Ok(out)
    }
}

pub struct Chain<A, B> {
    first: A,
    second: B,
}

impl<A: Codec, B: Codec> Codec for Chain<A, B> {
    fn name(&self) -> &'static str {
        "chain"
    }

    fn encode(&self, input: &[u8]) -> Vec<u8> {
        self.second.encode(&self.first.encode(input))
    }

    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError> {
        let middle = self.second.decode(input).map_err(|e| DecodeError::Inner(Box::new(e), self.second.name()))?;
        self.first.decode(&middle).map_err(|e| DecodeError::Inner(Box::new(e), self.first.name()))
    }
}

impl<T: Codec + ?Sized> Codec for Box<T> {
    fn name(&self) -> &'static str {
        (**self).name()
    }
    fn encode(&self, input: &[u8]) -> Vec<u8> {
        (**self).encode(input)
    }
    fn decode(&self, input: &[u8]) -> Result<Vec<u8>, DecodeError> {
        (**self).decode(input)
    }
}

fn show(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if text.chars().all(|c| !c.is_control()) => text.to_string(),
        _ => format!("{bytes:?}"),
    }
}

fn report<C: Codec + ?Sized>(codec: &C, input: &[u8]) {
    let encoded = codec.encode(input);
    let ratio = if input.is_empty() { 0.0 } else { encoded.len() as f64 / input.len() as f64 };
    println!("{:>9} {:<22} -> {} ({ratio:.2}x)", codec.name(), show(input), show(&encoded));
    assert!(codec.round_trip(input), "{} must give the input back", codec.name());
}

fn main() {
    let samples: [&[u8]; 6] = [b"", b"f", b"fo", b"foobar", b"aaaaaaaabbbcccccccccccc", &[0, 255, 254, 62, 63, 250]];
    let codecs: Vec<Box<dyn Codec>> = vec![
        Box::new(Hex { upper: false }),
        Box::new(Base64::standard()),
        Box::new(Base64::url_safe()),
        Box::new(RunLength),
        Box::new(RunLength.then(Hex { upper: true })),
        Box::new(RunLength.then(Base64::standard()).then(Hex { upper: false })),
    ];
    for codec in &codecs {
        for sample in samples {
            report(codec.as_ref(), sample);
        }
    }
    let long: Vec<u8> = (0..600u32).map(|i| (i / 150) as u8 * 7).collect();
    let packed = RunLength.encode(&long);
    println!("600 bytes in runs -> {} bytes: {packed:?}", packed.len());

    let bad: [(&dyn Codec, &[u8]); 8] = [
        (&Hex { upper: false }, b"abc"),
        (&Hex { upper: false }, b"0g"),
        (&Base64::standard(), b"Zm9v!A=="),
        (&Base64::standard(), b"Zm9"),
        (&Base64::url_safe(), b"Zm9vYg"),
        (&RunLength, &[3, 65, 2]),
        (&RunLength, &[0, 65]),
        (&codecs[5], b"0341zz"),
    ];
    for (codec, input) in bad {
        match codec.decode(input) {
            Ok(bytes) => println!("{} decodes {:?} to {:?}", codec.name(), show(input), show(&bytes)),
            Err(e) => println!("{} rejects {:?}: {e}", codec.name(), show(input)),
        }
    }
    let nested = RunLength.then(Hex { upper: false }).decode(b"0061").unwrap_err();
    println!("{nested:?}");
    let boxed: Box<dyn std::error::Error + Send + Sync> = nested.into();
    println!("as std error: {boxed}");
}
