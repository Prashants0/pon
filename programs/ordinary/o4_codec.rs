// Records to bytes and back: Encode and Decode traits, each type with its own way to fail, joined for nested types.
use std::collections::BTreeMap;
use std::fmt::{self, Debug, Display};

trait Encode {
    fn encode(&self, out: &mut Vec<u8>);
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode(&mut out);
        out
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

#[derive(Debug, PartialEq)]
struct Short {
    at: usize,
    wanted: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Short> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len()).ok_or(Short { at: self.at, wanted: n })?;
        let piece = &self.bytes[self.at..end];
        self.at = end;
        Ok(piece)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Short> {
        Ok(self.take(N)?.try_into().expect("the length was asked for"))
    }
}

trait Decode: Sized {
    type Error: Debug + Display + From<Short>;
    fn decode(reader: &mut Reader<'_>) -> Result<Self, Self::Error>;
    fn from_bytes(bytes: &[u8]) -> Result<Self, Self::Error> {
        let mut reader = Reader { bytes, at: 0 };
        let value = Self::decode(&mut reader)?;
        // What is left over is asked for as "more bytes than there are" in reverse: at the end, wanting none.
        if reader.at == bytes.len() { Ok(value) } else { Err(Short { at: reader.at, wanted: 0 }.into()) }
    }
}

impl Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.wanted == 0 { write!(f, "bytes left over from {}", self.at) } else { write!(f, "{} more bytes wanted at {}", self.wanted, self.at) }
    }
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Encode for $t {
            fn encode(&self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
        }
        impl Decode for $t {
            type Error = Short;
            fn decode(reader: &mut Reader<'_>) -> Result<Self, Short> { Ok(<$t>::from_le_bytes(reader.array()?)) }
        }
    )*};
}
numbers!(u8, u16, u32, u64, i32, i64, f64);

/// Lengths as variable-length numbers: seven bits a byte, the high bit says that more follow.
struct Len(usize);

impl Encode for Len {
    fn encode(&self, out: &mut Vec<u8>) {
        let mut n = self.0;
        while n >= 0x80 {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }
}

impl Decode for Len {
    type Error = Short;
    fn decode(reader: &mut Reader<'_>) -> Result<Len, Short> {
        let (mut n, mut shift) = (0usize, 0);
        loop {
            let [b] = reader.array()?;
            n |= ((b & 0x7f) as usize) << shift;
            if b & 0x80 == 0 || shift >= 56 {
                return Ok(Len(n));
            }
            shift += 7;
        }
    }
}

#[derive(Debug)]
enum TextError {
    Short(Short),
    NotUtf8 { at: usize, valid: usize },
}

impl From<Short> for TextError {
    fn from(s: Short) -> Self {
        TextError::Short(s)
    }
}

impl Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextError::Short(s) => Display::fmt(s, f),
            TextError::NotUtf8 { at, valid } => write!(f, "the text at {at} is not UTF-8 after {valid} bytes"),
        }
    }
}

impl Encode for str {
    fn encode(&self, out: &mut Vec<u8>) {
        Len(self.len()).encode(out);
        out.extend_from_slice(self.as_bytes());
    }
}
impl Encode for String {
    fn encode(&self, out: &mut Vec<u8>) {
        self.as_str().encode(out)
    }
}
impl Decode for String {
    type Error = TextError;
    fn decode(reader: &mut Reader<'_>) -> Result<String, TextError> {
        let Len(n) = Len::decode(reader)?;
        let at = reader.at;
        let bytes = reader.take(n)?;
        std::str::from_utf8(bytes).map(str::to_owned).map_err(|e| TextError::NotUtf8 { at, valid: e.valid_up_to() })
    }
}

#[derive(Debug)]
enum ListError<E> {
    Short(Short),
    Item { index: usize, error: E },
}

impl<E> From<Short> for ListError<E> {
    fn from(s: Short) -> Self {
        ListError::Short(s)
    }
}

impl<E: Display> Display for ListError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListError::Short(s) => Display::fmt(s, f),
            ListError::Item { index, error } => write!(f, "item {index}: {error}"),
        }
    }
}

impl<T: Encode> Encode for [T] {
    fn encode(&self, out: &mut Vec<u8>) {
        Len(self.len()).encode(out);
        self.iter().for_each(|item| item.encode(out));
    }
}
impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        self.as_slice().encode(out)
    }
}
impl<T: Decode> Decode for Vec<T> {
    type Error = ListError<T::Error>;
    fn decode(reader: &mut Reader<'_>) -> Result<Vec<T>, Self::Error> {
        let Len(n) = Len::decode(reader)?;
        (0..n).map(|index| T::decode(reader).map_err(|error| ListError::Item { index, error })).collect()
    }
}

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            None => out.push(0),
            Some(v) => {
                out.push(1);
                v.encode(out);
            }
        }
    }
}
impl<T: Decode> Decode for Option<T> {
    type Error = T::Error;
    fn decode(reader: &mut Reader<'_>) -> Result<Option<T>, T::Error> {
        let [tag] = reader.array()?;
        if tag == 0 { Ok(None) } else { T::decode(reader).map(Some) }
    }
}

impl<A: Encode, B: Encode> Encode for (A, B) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}

impl<K: Encode, V: Encode> Encode for BTreeMap<K, V> {
    fn encode(&self, out: &mut Vec<u8>) {
        Len(self.len()).encode(out);
        for (k, v) in self {
            k.encode(out);
            v.encode(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Sensor { unit: String, range: (f64, f64) },
    Switch(bool),
    Gateway,
}

#[derive(Debug, Clone, PartialEq)]
struct Device {
    id: u32,
    name: String,
    kind: Kind,
    readings: Vec<i32>,
    parent: Option<u32>,
    labels: Vec<String>,
}

#[derive(Debug)]
enum DeviceError {
    Short(Short),
    Name(TextError),
    UnknownKind(u8),
    Unit(TextError),
    EmptyRange(f64, f64),
    Readings(ListError<Short>),
    Labels(ListError<TextError>),
}

impl From<Short> for DeviceError {
    fn from(s: Short) -> Self {
        DeviceError::Short(s)
    }
}

impl Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeviceError::Short(s) => write!(f, "device: {s}"),
            DeviceError::Name(e) => write!(f, "name: {e}"),
            DeviceError::UnknownKind(k) => write!(f, "kind {k} is not known"),
            DeviceError::Unit(e) => write!(f, "unit: {e}"),
            DeviceError::EmptyRange(a, b) => write!(f, "range {a}..{b} is empty"),
            DeviceError::Readings(e) => write!(f, "readings: {e}"),
            DeviceError::Labels(e) => write!(f, "labels: {e}"),
        }
    }
}

impl Encode for Device {
    fn encode(&self, out: &mut Vec<u8>) {
        self.id.encode(out);
        self.name.encode(out);
        match &self.kind {
            Kind::Sensor { unit, range } => {
                out.push(1);
                unit.encode(out);
                range.encode(out);
            }
            Kind::Switch(on) => out.extend([2, *on as u8]),
            Kind::Gateway => out.push(3),
        }
        self.readings.encode(out);
        self.parent.encode(out);
        self.labels.encode(out);
    }
}

impl Decode for Device {
    type Error = DeviceError;
    fn decode(reader: &mut Reader<'_>) -> Result<Device, DeviceError> {
        let id = u32::decode(reader)?;
        let name = String::decode(reader).map_err(DeviceError::Name)?;
        let kind = match u8::decode(reader)? {
            1 => {
                let unit = String::decode(reader).map_err(DeviceError::Unit)?;
                let (low, high) = (f64::decode(reader)?, f64::decode(reader)?);
                if !(low < high) {
                    return Err(DeviceError::EmptyRange(low, high));
                }
                Kind::Sensor { unit, range: (low, high) }
            }
            2 => Kind::Switch(u8::decode(reader)? != 0),
            3 => Kind::Gateway,
            other => return Err(DeviceError::UnknownKind(other)),
        };
        Ok(Device {
            id,
            name,
            kind,
            readings: Decode::decode(reader).map_err(DeviceError::Readings)?,
            parent: Decode::decode(reader)?,
            labels: Decode::decode(reader).map_err(DeviceError::Labels)?,
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

fn round_trip<T: Encode + Decode + PartialEq + Debug>(value: T) {
    let bytes = value.to_bytes();
    match T::from_bytes(&bytes) {
        Ok(back) if back == value => println!("{value:?} = {} ({} bytes)", hex(&bytes[..bytes.len().min(24)]), bytes.len()),
        Ok(back) => println!("{value:?} came back as {back:?}"),
        Err(e) => println!("{value:?} failed: {e}"),
    }
}

fn main() {
    round_trip(0x1234u16);
    round_trip(-2i32);
    round_trip(1.5f64);
    round_trip(String::from("héllo 🦀"));
    round_trip(vec![1u8, 2, 3]);
    round_trip(vec![Some(7u64), None]);
    round_trip(vec![vec![String::new(), "a".repeat(130)], vec![]]);
    for n in [0usize, 1, 127, 128, 300, 16_384, usize::MAX] {
        let bytes = Len(n).to_bytes();
        println!("len {n} = {} -> {}", hex(&bytes), Len::from_bytes(&bytes).map_or(0, |l| l.0));
    }
    let thermo = Device { id: 7, name: "Küche".into(), kind: Kind::Sensor { unit: "°C".into(), range: (-40.0, 85.5) }, readings: vec![215, 220, -3], parent: Some(1), labels: vec!["indoor".into(), "öl".into()] };
    let switch = Device { id: 300, name: String::new(), kind: Kind::Switch(true), readings: vec![], parent: None, labels: vec![] };
    let gateway = Device { kind: Kind::Gateway, id: 1, ..switch.clone() };
    let all = vec![thermo.clone(), switch, gateway];
    let bytes = all.to_bytes();
    println!("{} devices in {} bytes: {} ...", all.len(), bytes.len(), hex(&bytes[..20]));
    println!("back the same: {}", Vec::<Device>::from_bytes(&bytes).unwrap() == all);

    let good = thermo.to_bytes();
    println!("{}", hex(&good));
    let broken = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = good.clone();
        change(&mut bytes);
        match Device::from_bytes(&bytes) {
            Ok(d) => println!("  still a device: {} with {:?}", d.name, d.kind),
            Err(e) => println!("  {e}  [{e:?}]"),
        }
    };
    broken(&|b| b.truncate(3));
    broken(&|b| b.truncate(8));
    broken(&|b| b[5] = 0xff);
    broken(&|b| b[4] = 200);
    broken(&|b| b[11] = 9);
    broken(&|b| b[13] = 0x80);
    broken(&|b| b[16..24].copy_from_slice(&90.0f64.to_le_bytes()));
    broken(&|b| b[16..24].copy_from_slice(&f64::NAN.to_le_bytes()));
    broken(&|b| b[32] = 4);
    broken(&|b| b.push(0));
    broken(&|b| {
        let n = b.len();
        b[n - 1] = 0xc3
    });
    broken(&|b| b[11] = 2);
    let mut list = vec![thermo.clone(), thermo].to_bytes();
    let n = list.len();
    list[n - 2] = 0xff;
    println!("{}", Vec::<Device>::from_bytes(&list).unwrap_err());
    let mut counts = BTreeMap::new();
    for word in "a b a c b a".split(' ') {
        *counts.entry(word.to_string()).or_insert(0u16) += 1;
    }
    println!("{}", hex(&counts.to_bytes()));
    println!("{:?}", Vec::<Option<String>>::from_bytes(&[2, 1, 1, 0xff, 0]).map_err(|e| e.to_string()));
}
