//! Tuples and numbers: one trait for many types, with macros that count and recurse.
use std::fmt::Write as _;

pub trait Pack {
    const SIZE: usize;
    fn pack(&self, out: &mut Vec<u8>);
    fn unpack(from: &mut &[u8]) -> Option<Self>
    where
        Self: Sized;
}

macro_rules! pack_numbers {
    ($($t:ty)*) => {
        $(
            impl Pack for $t {
                const SIZE: usize = (<$t>::BITS / 8) as usize;
                #[inline]
                fn pack(&self, out: &mut Vec<u8>) {
                    out.extend(self.to_be_bytes());
                }
                fn unpack(from: &mut &[u8]) -> Option<$t> {
                    let (head, rest) = from.split_at_checked(Self::SIZE)?;
                    *from = rest;
                    Some(<$t>::from_be_bytes(head.try_into().unwrap()))
                }
            }
        )*
    };
}
pack_numbers!(u8 i8 u16 i16 u32 i32 u64 i64 u128);

impl Pack for bool {
    const SIZE: usize = 1;
    fn pack(&self, out: &mut Vec<u8>) { out.push(*self as u8) }
    fn unpack(from: &mut &[u8]) -> Option<bool> {
        match u8::unpack(from)? { 0 => Some(false), 1 => Some(true), _ => None }
    }
}

macro_rules! pack_tuples {
    () => {};
    ($first:ident $($rest:ident)*) => {
        #[allow(non_snake_case)]
        impl<$first: Pack, $($rest: Pack),*> Pack for ($first, $($rest,)*) {
            const SIZE: usize = $first::SIZE $(+ $rest::SIZE)*;
            fn pack(&self, out: &mut Vec<u8>) {
                let ($first, $($rest,)*) = self;
                $first.pack(out);
                $($rest.pack(out);)*
            }
            fn unpack(from: &mut &[u8]) -> Option<Self> {
                Some(($first::unpack(from)?, $($rest::unpack(from)?,)*))
            }
        }
        pack_tuples!($($rest)*);
    };
}
pack_tuples!(A B C D E);

impl<T: Pack, const N: usize> Pack for [T; N] {
    const SIZE: usize = N * T::SIZE;
    fn pack(&self, out: &mut Vec<u8>) { for x in self { x.pack(out); } }
    fn unpack(from: &mut &[u8]) -> Option<Self> {
        let mut all = Vec::with_capacity(N);
        for _ in 0..N { all.push(T::unpack(from)?); }
        all.try_into().ok()
    }
}

macro_rules! packed_struct {
    (struct $name:ident { $($field:ident: $t:ty),+ $(,)? }) => {
        #[derive(Debug, PartialEq, Clone)]
        struct $name { $($field: $t),+ }
        impl Pack for $name {
            const SIZE: usize = 0 $(+ <$t as Pack>::SIZE)+;
            fn pack(&self, out: &mut Vec<u8>) { $(self.$field.pack(out);)+ }
            fn unpack(from: &mut &[u8]) -> Option<Self> { Some(Self { $($field: Pack::unpack(from)?),+ }) }
        }
    };
}
packed_struct! {
    struct Header { magic: [u8; 4], version: u16, flags: (bool, bool), length: u64 }
}

macro_rules! max {
    ($x:expr) => { $x };
    ($x:expr, $($rest:expr),+) => {{ let (a, b) = ($x, max!($($rest),+)); if a > b { a } else { b } }};
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| { let _ = write!(s, "{b:02x}"); s })
}
fn round<T: Pack + PartialEq + std::fmt::Debug>(x: T) -> usize {
    let mut out = vec![];
    x.pack(&mut out);
    let mut from = &out[..];
    let y = T::unpack(&mut from);
    println!("{:?} -> {} ({} bytes)", x, hex(&out), T::SIZE);
    assert_eq!(y.as_ref(), Some(&x));
    assert!(from.is_empty() && out.len() == T::SIZE);
    T::SIZE
}

fn main() {
    let sizes = [
        round(1u8), round(-2i16), round((1u8, true)), round((7i32,)),
        round([(1u16, false); 3]), round((1u8, 2u16, 3u32, 4u64, -5i8)),
        round(Header { magic: *b"TOVI\0", version: 3, flags: (true, false), length: u64::MAX }),
    ];
    println!("{sizes:?} {}", max!(sizes[0], sizes[3], sizes[6], sizes[5]));
    println!("{:?}", <(u8, bool)>::unpack(&mut &[1, 2][..]));
    println!("{:?}", Header::unpack(&mut &b"TOVI"[..]));
    const TOTAL: usize = <(Header, u128) as Pack>::SIZE;
    println!("{TOTAL} {}", max!("a", "c", "b"));
}
