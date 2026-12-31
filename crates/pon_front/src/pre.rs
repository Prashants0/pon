//! Build-time prepared library (`std.pon`, `collections.pon`, `process.pon`, `io.pon`,
//! `extras.pon`, `shared.pon`, `library.pon`, `sort.pon`).
//!
//! Writer and reader for every type and for the outer file layout derive from single-source
//! macros (`codec_struct!`, `codec_enum!`, `codec_unit!`, `fixed_le_struct!`). Lookup tables
//! are zero-copy little-endian slices; signatures, plans and library IR decode lazily on demand.
use crate::families::{Family, Member};
use crate::check::{Hold, Keep, Kept, Plan, Planned};
use crate::instance::{Calls, STD, STD_TEXT, WrittenTraits, is_std, std_files, std_text, target_platform};
use crate::types::{FEW, Kind};
use crate::modules::{Is, Module, Modules, Name, Space};
use crate::{
    AliasSig, Around, AssocSig, Body, Bound, ConstSig, ConstValue, FieldSig, Fixed, FnSig, Form, Generics,
    ImplSig, Known, Len, Lowered, MethodSig, Of, Prim, Sig, Sigs, StructSig, TraitRef, TraitSig,
    Type, VariantSig,
};
use pon_ir::{
    AtomicOp, BinOp, BitOp, Block, BlockId, CFn, CmpOp, FloatOp, Inst, IrFn, Local, Pos, Promise, Slot, SlotId,
    SymId, Table, Term, Ty, Value,
};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

const MAGIC: u32 = 0x504F_4E3B;

#[derive(Debug, PartialEq, Eq)]
pub enum PreErr { Eof, BadUtf8, BadTag, BadIndex, BadMagic, StaleSource }

// ------------------------------------------------------------ Single-source Codec

struct Enc {
    buf: Vec<u8>,
    str_map: HashMap<Box<str>, u32>,
    str_bytes: Vec<u8>,
    str_ends: Vec<u8>,
    str_count: u32,
    std_index: HashMap<u64, Vec<usize>>,
    text: &'static str,
}
impl Enc {
    fn new() -> Self { Self { buf: Vec::with_capacity(65536), str_map: HashMap::new(), str_bytes: vec![], str_ends: vec![], str_count: 0, std_index: HashMap::new(), text: std_text(target_platform()) } }
    fn with_std_index() -> Self {
        let mut e = Self::new();
        let b = e.text.as_bytes();
        let mut pos = 0;
        while pos < b.len() {
            let end = b[pos..].iter().position(|&c| c == b'\n').map_or(b.len(), |i| pos + i);
            let mut s = pos;
            while s < end && matches!(b[s], b' ' | b'\t') { s += 1; }
            if end - s >= 8 { e.std_index.entry(u64::from_le_bytes(b[s..s + 8].try_into().unwrap())).or_default().push(s); }
            pos = end + 1;
        }
        e
    }
    fn find_in_std(&self, text: &str) -> Option<(u32, u32)> {
        let tb = text.as_bytes();
        if tb.len() < 8 { return None; }
        let key = u64::from_le_bytes(tb[..8].try_into().unwrap());
        self.std_index.get(&key)?.iter().copied().find(|&off| self.text.as_bytes().get(off..off + tb.len()) == Some(tb)).map(|off| (off as u32, tb.len() as u32))
    }
    fn push_u8(&mut self, v: u8) { self.buf.push(v); }
    fn push_vu32(&mut self, mut v: u32) { while v >= 0x80 { self.buf.push(v as u8 | 0x80); v >>= 7; } self.buf.push(v as u8); }
    fn push_vu64(&mut self, mut v: u64) { while v >= 0x80 { self.buf.push(v as u8 | 0x80); v >>= 7; } self.buf.push(v as u8); }
    fn intern_str(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.str_map.get(s) { return id; }
        let id = self.str_count;
        self.str_count += 1;
        self.str_bytes.extend_from_slice(s.as_bytes());
        self.str_ends.extend_from_slice(&(self.str_bytes.len() as u32).to_le_bytes());
        self.str_map.insert(s.into(), id);
        id
    }
    fn take_buf(&mut self) -> Vec<u8> { std::mem::take(&mut self.buf) }
}

struct Dec<'a> { b: &'a [u8], p: usize, str_bytes: &'a [u8], str_ends: &'a [u8] }

fn str_at<'a>(str_bytes: &'a [u8], str_ends: &[u8], id: u32) -> Result<&'a str, PreErr> {
    let off = (id as usize).checked_mul(4).ok_or(PreErr::BadIndex)?;
    let end = u32::from_le_bytes(str_ends.get(off..off + 4).ok_or(PreErr::BadIndex)?.try_into().unwrap()) as usize;
    let start = if id == 0 { 0 } else { u32::from_le_bytes(str_ends[off - 4..off].try_into().unwrap()) as usize };
    std::str::from_utf8(str_bytes.get(start..end).ok_or(PreErr::BadIndex)?).map_err(|_| PreErr::BadUtf8)
}

impl<'a> Dec<'a> {
    fn new(b: &'a [u8], str_bytes: &'a [u8], str_ends: &'a [u8]) -> Self { Self { b, p: 0, str_bytes, str_ends } }
    fn is_eof(&self) -> bool { self.p == self.b.len() }
    fn read_u8(&mut self) -> Result<u8, PreErr> { let v = *self.b.get(self.p).ok_or(PreErr::Eof)?; self.p += 1; Ok(v) }
    fn read_vu32(&mut self) -> Result<u32, PreErr> {
        let (mut v, mut shift) = (0u32, 0u32);
        loop { let x = self.read_u8()?; if shift >= 32 { return Err(PreErr::BadTag); } v |= ((x & 0x7f) as u32) << shift; if x < 0x80 { return Ok(v); } shift += 7; }
    }
    fn read_vu64(&mut self) -> Result<u64, PreErr> {
        let (mut v, mut shift) = (0u64, 0u32);
        loop { let x = self.read_u8()?; if shift >= 64 { return Err(PreErr::BadTag); } v |= ((x & 0x7f) as u64) << shift; if x < 0x80 { return Ok(v); } shift += 7; }
    }
    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], PreErr> {
        let end = self.p.checked_add(n).ok_or(PreErr::Eof)?;
        let s = self.b.get(self.p..end).ok_or(PreErr::Eof)?;
        self.p = end;
        Ok(s)
    }
    fn read_str(&mut self) -> Result<&'a str, PreErr> { let id = self.read_vu32()?; str_at(self.str_bytes, self.str_ends, id) }
}

/// Zero-copy slice borrowed from the binary blob.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Blob<'a>(&'a [u8]);

trait Codec<'a>: Sized {
    fn enc(&self, e: &mut Enc);
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr>;
}

impl<'a> Codec<'a> for Blob<'a> {
    fn enc(&self, e: &mut Enc) { e.push_vu32(self.0.len() as u32); e.buf.extend_from_slice(self.0); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { let n = d.read_vu32()? as usize; Ok(Blob(d.read_bytes(n)?)) }
}
impl<'a> Codec<'a> for u8 {
    fn enc(&self, e: &mut Enc) { e.push_u8(*self); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { d.read_u8() }
}
impl<'a> Codec<'a> for bool {
    fn enc(&self, e: &mut Enc) { e.push_u8(*self as u8); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { match d.read_u8()? { 0 => Ok(false), 1 => Ok(true), _ => Err(PreErr::BadTag) } }
}
impl<'a> Codec<'a> for u16 {
    fn enc(&self, e: &mut Enc) { e.push_vu32(*self as u32); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { u16::try_from(d.read_vu32()?).map_err(|_| PreErr::BadTag) }
}
impl<'a> Codec<'a> for u32 {
    fn enc(&self, e: &mut Enc) { e.push_vu32(*self); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { d.read_vu32() }
}
impl<'a> Codec<'a> for i32 {
    fn enc(&self, e: &mut Enc) { e.push_vu32(((*self << 1) ^ (*self >> 31)) as u32); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { let z = d.read_vu32()?; Ok(((z >> 1) as i32) ^ -((z & 1) as i32)) }
}
impl<'a> Codec<'a> for u64 {
    fn enc(&self, e: &mut Enc) { e.push_vu64(*self); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { d.read_vu64() }
}
impl<'a> Codec<'a> for SymId {
    fn enc(&self, e: &mut Enc) { e.buf.extend_from_slice(&self.0.to_le_bytes()); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(SymId(u32::from_le_bytes(d.read_bytes(4)?.try_into().unwrap()))) }
}
impl<'a> Codec<'a> for Box<str> {
    fn enc(&self, e: &mut Enc) { let id = e.intern_str(self); e.push_vu32(id); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(d.read_str()?.into()) }
}
impl<'a> Codec<'a> for Arc<str> {
    fn enc(&self, e: &mut Enc) { let id = e.intern_str(self); e.push_vu32(id); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(d.read_str()?.into()) }
}
impl<'a> Codec<'a> for String {
    fn enc(&self, e: &mut Enc) { let id = e.intern_str(self); e.push_vu32(id); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(d.read_str()?.to_owned()) }
}
impl<'a, T: Codec<'a>> Codec<'a> for Box<T> {
    fn enc(&self, e: &mut Enc) { (**self).enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Box::new(T::dec(d)?)) }
}
impl<'a, T: Codec<'a>> Codec<'a> for Arc<T> {
    fn enc(&self, e: &mut Enc) { (**self).enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Arc::new(T::dec(d)?)) }
}
impl<'a, T: Codec<'a>> Codec<'a> for Option<T> {
    fn enc(&self, e: &mut Enc) { match self { None => e.push_u8(0), Some(v) => { e.push_u8(1); v.enc(e); } } }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { match d.read_u8()? { 0 => Ok(None), 1 => Ok(Some(T::dec(d)?)), _ => Err(PreErr::BadTag) } }
}
impl<'a, T: Codec<'a>> Codec<'a> for Vec<T> {
    fn enc(&self, e: &mut Enc) { e.push_vu32(self.len() as u32); for x in self { x.enc(e); } }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> {
        let n = d.read_vu32()? as usize;
        let mut v = Vec::with_capacity(n.min(4096));
        for _ in 0..n { v.push(T::dec(d)?); }
        Ok(v)
    }
}
impl<'a, T: Codec<'a>> Codec<'a> for crate::written::Few<T> {
    fn enc(&self, e: &mut Enc) { self.0.enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Self(Codec::dec(d)?)) }
}
impl<'a, T: Codec<'a>> Codec<'a> for Box<[T]> {
    fn enc(&self, e: &mut Enc) { e.push_vu32(self.len() as u32); for x in self { x.enc(e); } }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Vec::<T>::dec(d)?.into_boxed_slice()) }
}
impl<'a, A: Codec<'a>, B: Codec<'a>> Codec<'a> for (A, B) {
    fn enc(&self, e: &mut Enc) { self.0.enc(e); self.1.enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok((A::dec(d)?, B::dec(d)?)) }
}
impl<'a, A: Codec<'a>, B: Codec<'a>, C: Codec<'a>, D: Codec<'a>> Codec<'a> for (A, B, C, D) {
    fn enc(&self, e: &mut Enc) { self.0.enc(e); self.1.enc(e); self.2.enc(e); self.3.enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok((A::dec(d)?, B::dec(d)?, C::dec(d)?, D::dec(d)?)) }
}
impl<'a, A: Codec<'a>, B: Codec<'a>, C: Codec<'a>> Codec<'a> for (A, B, C) {
    fn enc(&self, e: &mut Enc) { self.0.enc(e); self.1.enc(e); self.2.enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok((A::dec(d)?, B::dec(d)?, C::dec(d)?)) }
}
impl<'a> Codec<'a> for crate::written::Unsaid {
    fn enc(&self, e: &mut Enc) { self.0.enc(e) }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Self(bool::dec(d)?)) }
}
impl<'a, T: Codec<'a>, const N: usize> Codec<'a> for [T; N] {
    fn enc(&self, e: &mut Enc) { for x in self { x.enc(e); } }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> {
        let mut v = Vec::with_capacity(N);
        for _ in 0..N { v.push(T::dec(d)?); }
        v.try_into().map_err(|_| PreErr::BadTag)
    }
}
impl<'a> Codec<'a> for CFn {
    fn enc(&self, e: &mut Enc) { e.push_u8(*self as u8); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { CFn::ALL.get(d.read_u8()? as usize).copied().ok_or(PreErr::BadTag) }
}

macro_rules! codec_struct {
    ($ty:ident $(<$lt:lifetime>)? { $($f:ident),* $(,)? }) => {
        impl<'a> Codec<'a> for $ty $(<$lt>)? {
            fn enc(&self, e: &mut Enc) { let Self { $($f),* } = self; $( $f.enc(e); )* }
            fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Self { $( $f: Codec::dec(d)? ),* }) }
        }
    };
}
macro_rules! codec_newtype {
    ($($ty:ident),+ $(,)?) => { $(
        impl<'a> Codec<'a> for $ty {
            fn enc(&self, e: &mut Enc) { self.0.enc(e); }
            fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Self(Codec::dec(d)?)) }
        }
    )+ };
}
/// Single-source codec for fieldless enums (exhaustive check + auto-numbered table).
macro_rules! codec_unit {
    ($ty:ident: $($v:ident),+ $(,)?) => {
        impl<'a> Codec<'a> for $ty {
            fn enc(&self, e: &mut Enc) {
                const ALL: &[$ty] = &[$($ty::$v),+];
                match self { $($ty::$v => {})+ }
                e.push_u8(ALL.iter().position(|x| x == self).unwrap() as u8);
            }
            fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> {
                const ALL: &[$ty] = &[$($ty::$v),+];
                ALL.get(d.read_u8()? as usize).copied().ok_or(PreErr::BadTag)
            }
        }
    };
}
/// Single-source codec for general enums (unit, tuple, and struct variants; auto-numbered tags).
macro_rules! codec_enum {
    ($ty:ident { $($body:tt)* }) => { codec_enum!(@p $ty, e, d, tg, 0u8, [] [] $($body)*); };
    (@p $ty:ident, $e:ident, $d:ident, $tg:ident, $tag:expr, [$($enc:tt)*] [$($dec:tt)*]) => {
        impl<'a> Codec<'a> for $ty {
            fn enc(&self, $e: &mut Enc) { match self { $($enc)* } }
            fn dec($d: &mut Dec<'a>) -> Result<Self, PreErr> {
                let $tg = $d.read_u8()?;
                $($dec)*
                let _ = $tg;
                Err(PreErr::BadTag)
            }
        }
    };
    (@p $ty:ident, $e:ident, $d:ident, $tg:ident, $tag:expr, [$($enc:tt)*] [$($dec:tt)*] $var:ident ($($f:ident),+) $(, $($rest:tt)*)?) => {
        codec_enum!(@p $ty, $e, $d, $tg, ($tag) + 1,
            [$($enc)* $ty::$var($($f),+) => { $e.push_u8($tag); $( $f.enc($e); )+ },]
            [$($dec)* if $tg == ($tag) { return Ok($ty::$var($( { let $f = Codec::dec($d)?; $f } ),+)); }]
            $($($rest)*)?);
    };
    (@p $ty:ident, $e:ident, $d:ident, $tg:ident, $tag:expr, [$($enc:tt)*] [$($dec:tt)*] $var:ident {$($f:ident),+} $(, $($rest:tt)*)?) => {
        codec_enum!(@p $ty, $e, $d, $tg, ($tag) + 1,
            [$($enc)* $ty::$var { $($f),+ } => { $e.push_u8($tag); $( $f.enc($e); )+ },]
            [$($dec)* if $tg == ($tag) { return Ok($ty::$var { $( $f: Codec::dec($d)? ),+ }); }]
            $($($rest)*)?);
    };
    (@p $ty:ident, $e:ident, $d:ident, $tg:ident, $tag:expr, [$($enc:tt)*] [$($dec:tt)*] $var:ident $(, $($rest:tt)*)?) => {
        codec_enum!(@p $ty, $e, $d, $tg, ($tag) + 1,
            [$($enc)* $ty::$var => $e.push_u8($tag),]
            [$($dec)* if $tg == ($tag) { return Ok($ty::$var); }]
            $($($rest)*)?);
    };
}

enum BodyWire { StdSlice(u32, u32, u32), Inline(Box<str>, u32) }
codec_enum!(BodyWire { StdSlice(off, len, col), Inline(text, col) });
impl<'a> Codec<'a> for Body {
    fn enc(&self, e: &mut Enc) {
        match e.find_in_std(&self.text) {
            Some((off, len)) => BodyWire::StdSlice(off, len, self.col).enc(e),
            None => BodyWire::Inline(self.text.clone(), self.col).enc(e),
        }
    }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> {
        match BodyWire::dec(d)? {
            BodyWire::StdSlice(off, len, col) => {
                let end = (off as usize).checked_add(len as usize).ok_or(PreErr::BadIndex)?;
                Ok(Body { text: STD_TEXT.get(off as usize..end).ok_or(PreErr::BadIndex)?.into(), col })
            }
            BodyWire::Inline(text, col) => Ok(Body { text, col }),
        }
    }
}

// Type tables (one declaration per type)
codec_newtype!(Value, Local, BlockId, SlotId);
codec_unit!(Prim: Unit, Bool, I32, U32, I64, U64, Usize, I8, U8, I16, U16, F64, Isize, Char, F32, I128, U128, Never);
codec_unit!(Form: Plain, Tuple, Named);
codec_unit!(Calls: Shared, Changing, Once);
codec_unit!(Kind: Array, Slice, Ref, RefMut, Vec, Str, RefStr, String, Fault, Tuple, Option, Result);
codec_unit!(Hold: Ref, Mut, Value);
codec_unit!(Ty: Unit, Bool, I32, U32, I64, U64, Usize, I8, U8, I16, U16, F32, F64, F32x2, F32x4, F64x2);
codec_unit!(BinOp: Add, Sub, Mul, Div, Rem, And, Or, Xor, Shl, Shr);
codec_unit!(CmpOp: Eq, Ne, Lt, Le, Gt, Ge);
codec_unit!(FloatOp: Sqrt, Abs, Floor, Ceil, Trunc, Round);
codec_unit!(AtomicOp: Load, Store, Swap, CompareExchange, Add, Sub, And, Nand, Or, Xor, Min, Max, Fence, CompilerFence);
codec_unit!(BitOp: LeadingZeros, TrailingZeros, CountOnes, SwapBytes, ReverseBits);

codec_enum!(Len { Value(v), Text(t), Param(p), Open });
codec_enum!(ConstValue { Bits(b), Text(t) });
codec_enum!(Type {
    Prim(a), Named(a), Of(a), Param(a), Assoc(a), Opaque(a), Hidden(a), Array(a), Slice(a),
    Ref(a, b), RefMut(a, b), Vec(a), String, Str, Tuple(a), Option(a), Result(a), Fault(a),
    Open, Closure(a), Pointer(a), Dyn(a), Number(a),
});
codec_enum!(Sig { Fn(a), Struct(a), Const(a), Trait(a), Impl(a), Alias(a), Use(a), Modules(a) });
codec_enum!(Is { Item(a), Module(a) });
codec_unit!(Space: Type, Value);
impl<'a> Codec<'a> for Name {
    fn enc(&self, e: &mut Enc) { let Name { name, space, is, seen, star, vague, late: _, by: _ } = self; name.enc(e); space.enc(e); is.enc(e); seen.enc(e); star.enc(e); vague.enc(e); }
    fn dec(d: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Name { name: Codec::dec(d)?, space: Codec::dec(d)?, is: Codec::dec(d)?, seen: Codec::dec(d)?, star: Codec::dec(d)?, vague: Codec::dec(d)?, late: false, by: crate::modules::NOBODY }) }
}
codec_struct!(Module { path, up, at, names });
codec_struct!(Modules { list, blocks, homes, inside, hidden, order, unclear, index, whole });
// Without it, names are found more slowly.
impl<'a> Codec<'a> for crate::modules::Index {
    fn enc(&self, _: &mut Enc) {}
    fn dec(_: &mut Dec<'a>) -> Result<Self, PreErr> { Ok(Self::default()) }
}
codec_enum!(Inst {
    Const { ty, bits }, Checked, Get(a), Set(a, b), Bin { op, ty, a, b, trap, pos },
    Cmp { op, ty, a, b }, Not { ty, a }, Neg { ty, a, trap, pos }, Cast { from, to, a },
    Float { op, ty, a }, Fma { ty, a, b, c }, Bit { op, ty, a }, Rotate { left, ty, a, b }, MulHi { ty, a, b },
    Call { callee, args, ret, caller }, FnAddr(a), CallAt { args, ret },
    CallC { f, args }, Atomic { op, ty, args }, SlotAddr(a), StrAddr(a), TableAddr(a), Load { ty, addr, off },
    Store { ty, addr, off, a }, Copy { to, from, size, align }, Bounds { index, len, pos },
    PrintStr(a), PrintVal { ty, a }, PrintFixed { a, digits }, PrintBytes { addr, len },
    Format { ty, a, debug, buf }, FormatFixed { a, digits, buf }, PanicBytes { addr, len, pos },
});
codec_enum!(Term { Jump(a), Branch { cond, then, els }, Return(a), Panic { msg, pos }, Unreachable });

codec_struct!(Of { name, lives, args });
codec_struct!(TraitRef { name, lives, args, assoc });
codec_struct!(Bound { ty, of });
codec_struct!(Generics { lives, types, numbers, bounds, loose, outlives, lasting, defaults, opaque, exact, around });
codec_struct!(Around { gen_, this, of });
codec_struct!(FieldSig { name, ty, open, plain_prim });
codec_struct!(VariantSig { name, form, fields, number, usual });
codec_struct!(StructSig { fields, variants, form, derives, numbers, repr, generics, clone_at });
codec_struct!(ConstSig { ty, value, place, at });
codec_struct!(Fixed { text, constant });
codec_struct!(Family { gen_, at });
codec_struct!(Member { name, ty, of });
codec_struct!(AssocSig { name, bounds, loose, lives, own });
codec_struct!(MethodSig { name, sig, default });
codec_struct!(TraitSig { around, supers, assoc, methods, families });
codec_struct!(ImplSig { around, of, danger, assoc, methods, families, types });
codec_struct!(AliasSig { generics, ty });
codec_struct!(FnSig { params, ret, has_self, danger, typed, generics, body, fixed, tracked });
codec_struct!(Keep { root, steps, how, at, node, decl });
codec_struct!(Kept { params, ret, keeps, kind, fixed });
codec_struct!(Planned { key, sym, env, stars, borrow });
codec_struct!(Plan { calls, closures, decls, ifs, lasting, behind, again });
codec_struct!(Pos { line, col });
codec_struct!(Slot { size, align });
codec_struct!(Promise { param, size, unique, out });
codec_struct!(Block { start, end, term, loop_depth });
codec_struct!(Table { writable, bytes, links, funcs });
codec_struct!(IrFn { raw_access, sym, locals, param_count, ret, insts, blocks, slots, promises, mixes, strs, tables });
codec_struct!(Lowered { ir, callees, uses });
pub(crate) mod copies;
mod header;
pub(crate) use header::Header;

// ------------------------------------------------------------ Zero-copy fixed-width tables

trait FixedLe: Sized + Copy {
    const SIZE: usize;
    fn write_le(self, out: &mut Vec<u8>);
    fn read_le(b: &[u8]) -> Self;
}
impl FixedLe for u16 {
    const SIZE: usize = 2;
    #[inline] fn write_le(self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
    #[inline] fn read_le(b: &[u8]) -> Self { u16::from_le_bytes(b.try_into().unwrap()) }
}
impl FixedLe for u32 {
    const SIZE: usize = 4;
    #[inline] fn write_le(self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
    #[inline] fn read_le(b: &[u8]) -> Self { u32::from_le_bytes(b.try_into().unwrap()) }
}
impl FixedLe for SymId {
    const SIZE: usize = 4;
    #[inline] fn write_le(self, out: &mut Vec<u8>) { self.0.write_le(out); }
    #[inline] fn read_le(b: &[u8]) -> Self { SymId(u32::read_le(b)) }
}
impl FixedLe for (u32, u32, u32) {
    const SIZE: usize = 12;
    #[inline] fn write_le(self, out: &mut Vec<u8>) { self.0.write_le(out); self.1.write_le(out); self.2.write_le(out); }
    #[inline] fn read_le(b: &[u8]) -> Self { (u32::read_le(&b[0..4]), u32::read_le(&b[4..8]), u32::read_le(&b[8..12])) }
}
impl<const N: usize> FixedLe for [u32; N] {
    const SIZE: usize = N * 4;
    #[inline] fn write_le(self, out: &mut Vec<u8>) { for x in self { x.write_le(out); } }
    #[inline] fn read_le(b: &[u8]) -> Self { std::array::from_fn(|i| u32::read_le(&b[i * 4..i * 4 + 4])) }
}
macro_rules! fixed_le_struct {
    ($ty:ident { $($f:ident : $ft:ty),* $(,)? }) => {
        impl FixedLe for $ty {
            const SIZE: usize = 0 $( + <$ft as FixedLe>::SIZE )*;
            fn write_le(self, out: &mut Vec<u8>) { let Self { $($f),* } = self; $( FixedLe::write_le($f, out); )* }
            fn read_le(b: &[u8]) -> Self {
                let mut off = 0usize;
                $( let $f = <$ft as FixedLe>::read_le(&b[off..off + <$ft as FixedLe>::SIZE]); off += <$ft as FixedLe>::SIZE; )*
                let _ = off;
                Self { $($f),* }
            }
        }
    };
}

#[derive(Clone, Copy)]
struct LeTable<'a, T: FixedLe> { bytes: &'a [u8], _p: std::marker::PhantomData<T> }
impl<'a, T: FixedLe + 'a> LeTable<'a, T> {
    fn from_blob(b: &'a [u8]) -> Result<Self, PreErr> {
        if !b.len().is_multiple_of(T::SIZE) { return Err(PreErr::BadTag); }
        Ok(Self { bytes: b, _p: std::marker::PhantomData })
    }
    fn encode(items: &[T]) -> Vec<u8> { let mut out = Vec::with_capacity(items.len() * T::SIZE); for &x in items { x.write_le(&mut out); } out }
    #[inline] fn len(&self) -> usize { self.bytes.len() / T::SIZE }
    #[inline] fn get(&self, i: usize) -> Option<T> { let o = i.checked_mul(T::SIZE)?; Some(T::read_le(self.bytes.get(o..o + T::SIZE)?)) }
    #[inline] fn range(&self, s: usize, l: usize) -> impl Iterator<Item = T> + 'a { self.bytes[s * T::SIZE..(s + l) * T::SIZE].chunks_exact(T::SIZE).map(T::read_le) }
}

#[derive(Clone, Copy)] struct PreSym { name_start: u32, name_end: u32, hash: u32, sig_off: u32, sig_len: u32, plan_off: u32, plan_len: u32, head_off: u32, head_len: u32 }
fixed_le_struct!(PreSym { name_start: u32, name_end: u32, hash: u32, sig_off: u32, sig_len: u32, plan_off: u32, plan_len: u32, head_off: u32, head_len: u32 });
#[derive(Clone, Copy)] struct PreWritten { custom: u16, special: u16, needs_idx: u16 }
fixed_le_struct!(PreWritten { custom: u16, special: u16, needs_idx: u16 });
#[derive(Clone, Copy)] struct PreLibFn { sig_off: u32, sig_len: u32, ir_off: u32, ir_len: u32 }
fixed_le_struct!(PreLibFn { sig_off: u32, sig_len: u32, ir_off: u32, ir_len: u32 });

struct PreFile<'a> {
    magic: u32, source_hash: u64, source_lens: [u32; 4],
    str_bytes: Blob<'a>, str_ends: Blob<'a>, sym_text: Blob<'a>, slots: Blob<'a>, syms: Blob<'a>,
    known: Vec<SymId>, calls: [SymId; 3], operators: Vec<SymId>, sized: SymId, box_sym: SymId, cell_sym: SymId, pointer_sym: SymId,
    impls_of_idx: Blob<'a>, impl_syms: Blob<'a>, methods: Blob<'a>, method_traits: Blob<'a>,
    written: Blob<'a>, written_needs: Blob<'a>, lib_named_count: u32, lib_syms: Blob<'a>,
    sig_blob: Blob<'a>, plan_blob: Blob<'a>, lib_sig_blob: Blob<'a>, lib_ir_blob: Blob<'a>,
    copies: Blob<'a>, generic: Blob<'a>, copy_data: Blob<'a>,
}
codec_struct!(PreFile<'a> {
    magic, source_hash, source_lens, str_bytes, str_ends, sym_text, slots, syms,
    known, calls, operators, sized, box_sym, cell_sym, pointer_sym,
    impls_of_idx, impl_syms, methods, method_traits,
    written, written_needs, lib_named_count, lib_syms,
    sig_blob, plan_blob, lib_sig_blob, lib_ir_blob, copies, generic, copy_data,
});

fn source_lens(text: &str) -> [u32; 4] { [text.len() as u32, crate::library::LIB_SRC.len() as u32, crate::library::SORT_SRC.len() as u32, crate::library::TABLES.len() as u32] }

pub fn source_hash() -> u64 { version(std_text(target_platform()).as_bytes()) }
fn version(text: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in [text, include_bytes!("pre/copies.txt").as_slice(), crate::library::LIB_SRC.as_bytes(), crate::library::SORT_SRC.as_bytes(), crate::library::TABLES.as_bytes(), include_bytes!("../../pon_ir/src/lib.rs").as_slice()] {
        for &b in part { h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3); }
        h = (h ^ 0xff).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// ------------------------------------------------------------ Runtime lazy reader

static INSTALLED: OnceLock<(&'static [u8], u64)> = OnceLock::new();
static LOADED: OnceLock<Option<PreLib>> = OnceLock::new();
#[cfg(test)]
thread_local! { static TEST_OVERRIDE: std::cell::Cell<Option<Option<&'static PreLib>>> = const { std::cell::Cell::new(None) }; }

/// Install the build-time prepared library bytes (called once at process startup by `pon`).
pub fn install(bytes: &'static [u8], version: u64) { let _ = INSTALLED.set((bytes, version)); }

#[inline]
pub(crate) fn get() -> Option<&'static PreLib> {
    if !crate::instance::is_host_platform() { return None; }
    #[cfg(test)]
    if let Some(ov) = TEST_OVERRIDE.with(|c| c.get()) { return ov; }
    if let Some(loaded) = LOADED.get() { return loaded.as_ref(); }
    get_slow()
}
#[cold]
#[inline(never)]
fn get_slow() -> Option<&'static PreLib> {
    let (bytes, version) = *INSTALLED.get()?;
    if bytes.is_empty() { return None; }
    LOADED.get_or_init(|| PreLib::load(bytes, version).ok()).as_ref()
}

// Allocate the lazy cells in small groups. Most programs use only a fraction
// of the library, and many need no function plans at all during checking.
struct Cells<T>(Vec<OnceLock<Box<[OnceLock<T>; 32]>>>);
impl<T> Cells<T> {
    fn new(len: usize) -> Self {
        Self((0..len.div_ceil(32)).map(|_| OnceLock::new()).collect())
    }
    /// What is there, if it was made before.
    #[inline]
    fn get(&self, i: usize) -> Option<&T> { self.0.get(i / 32)?.get()?[i % 32].get() }
}
impl<T> std::ops::Index<usize> for Cells<T> {
    type Output = OnceLock<T>;
    #[inline]
    fn index(&self, i: usize) -> &Self::Output {
        &self.0[i / 32].get_or_init(|| Box::new([const { OnceLock::new() }; 32]))[i % 32]
    }
}

pub(crate) struct PreLib {
    #[cfg(test)] source_hash_val: u64,
    text: &'static [u8], str_bytes: &'static [u8], str_ends: &'static [u8],
    slots: LeTable<'static, u32>, syms: LeTable<'static, PreSym>,
    sigs: Cells<Box<Sig>>, plans: Cells<Arc<Plan>>, headers: Cells<Box<header::Header>>,
    pub(crate) known: Vec<SymId>, pub(crate) by_sym: Vec<Option<Known>>, pub(crate) calls: [SymId; 3], pub(crate) operators: Vec<SymId>,
    pub(crate) sized: SymId, pub(crate) box_sym: SymId, pub(crate) cell_sym: SymId, pub(crate) pointer_sym: SymId,
    impls_of_idx: LeTable<'static, [u32; 4]>, impl_syms: LeTable<'static, SymId>,
    methods: LeTable<'static, (u32, u32, u32)>, method_traits: LeTable<'static, SymId>,
    written: LeTable<'static, PreWritten>, written_needs: LeTable<'static, [u32; Known::NAMES.len()]>,
    pub(crate) lib_named_count: usize, lib_syms: LeTable<'static, PreLibFn>, lib_sigs: Cells<Box<Sig>>,
    sig_blob: &'static [u8], plan_blob: &'static [u8], lib_sig_blob: &'static [u8], lib_ir_blob: &'static [u8],
    copies: LeTable<'static, [u32; 2]>, generic: LeTable<'static, [u32; 4]>, copy_data: &'static [u8],
}

impl PreLib {
    pub(crate) fn load(blob: &'static [u8], version: u64) -> Result<Self, PreErr> {
        let mut d = Dec::new(blob, &[], &[]);
        let f = PreFile::dec(&mut d)?;
        if !d.is_eof() { return Err(PreErr::BadTag); }
        if f.magic != MAGIC { return Err(PreErr::BadMagic); }
        if f.source_lens != source_lens(STD_TEXT) { return Err(PreErr::StaleSource); }
        if f.source_hash != version { return Err(PreErr::StaleSource); }
        let text = f.sym_text.0;
        if !f.str_ends.0.len().is_multiple_of(4) { return Err(PreErr::BadTag); }
        let (syms, lib_syms) = (LeTable::from_blob(f.syms.0)?, LeTable::from_blob(f.lib_syms.0)?);
        // Trait solving asks for the reverse mapping at every obligation.
        // The tail of the library need not have a slot for every unrelated function.
        let count = f.known.iter().map(|s| s.0.wrapping_sub(STD) as usize).max().map_or(0, |i| i + 1);
        if count > syms.len() { return Err(PreErr::BadTag) }
        let mut by_sym = vec![None; count];
        for (&sym, k) in f.known.iter().zip(Known::ALL) {
            *by_sym.get_mut(sym.0.wrapping_sub(STD) as usize).ok_or(PreErr::BadTag)? = Some(k);
        }
        Ok(Self {
            by_sym,
            #[cfg(test)] source_hash_val: f.source_hash,
            text, str_bytes: f.str_bytes.0, str_ends: f.str_ends.0,
            slots: LeTable::from_blob(f.slots.0)?, syms,
            sigs: Cells::new(syms.len()), plans: Cells::new(syms.len()), headers: Cells::new(syms.len()),
            known: f.known, calls: f.calls, operators: f.operators, sized: f.sized, box_sym: f.box_sym, cell_sym: f.cell_sym, pointer_sym: f.pointer_sym,
            impls_of_idx: LeTable::from_blob(f.impls_of_idx.0)?, impl_syms: LeTable::from_blob(f.impl_syms.0)?,
            methods: LeTable::from_blob(f.methods.0)?, method_traits: LeTable::from_blob(f.method_traits.0)?,
            written: LeTable::from_blob(f.written.0)?, written_needs: LeTable::from_blob(f.written_needs.0)?,
            lib_named_count: f.lib_named_count as usize, lib_syms, lib_sigs: Cells::new(lib_syms.len()),
            sig_blob: f.sig_blob.0, plan_blob: f.plan_blob.0, lib_sig_blob: f.lib_sig_blob.0, lib_ir_blob: f.lib_ir_blob.0,
            copies: LeTable::from_blob(f.copies.0)?, generic: LeTable::from_blob(f.generic.0)?, copy_data: f.copy_data.0,
        })
    }
    #[inline] pub(crate) fn sym_count(&self) -> usize { self.syms.len() }
    #[inline] pub(crate) fn name_at(&self, i: usize) -> &'static str { std::str::from_utf8(self.bytes_at(i)).expect("valid std name") }
    #[inline] fn bytes_at(&self, i: usize) -> &'static [u8] {
        // Only the first two fields of a `PreSym`: this is asked for most often of all.
        let at = i * PreSym::SIZE;
        let two = u64::from_le_bytes(self.syms.bytes[at..at + 8].try_into().unwrap());
        &self.text[two as u32 as usize..(two >> 32) as usize]
    }
    #[inline] fn hash_at(&self, i: usize) -> u32 { let at = i * PreSym::SIZE + 8; u32::from_le_bytes(self.syms.bytes[at..at + 4].try_into().unwrap()) }
    #[inline]
    pub(crate) fn find(&self, name: &[u8], hash: u32) -> Option<usize> {
        let mask = self.slots.len().checked_sub(1)?;
        let mut h = hash as usize & mask;
        loop {
            let slot = self.slots.get(h)?;
            if slot == 0 { return None; }
            let i = slot as usize - 1;
            if self.hash_at(i) == hash && self.bytes_at(i) == name { return Some(i); }
            h = (h + 1) & mask;
        }
    }
    fn decode_at<T: for<'a> Codec<'a>>(&self, blob: &'static [u8], off: u32, len: u32) -> Result<T, PreErr> {
        T::dec(&mut Dec::new(&blob[off as usize..(off + len) as usize], self.str_bytes, self.str_ends))
    }
    #[inline]
    pub(crate) fn sig(&self, i: usize) -> Option<&Sig> {
        if let Some(sig) = self.sigs.get(i) { return Some(sig) }
        self.sig_slow(i)
    }
    #[cold]
    #[inline(never)]
    fn sig_slow(&self, i: usize) -> Option<&Sig> {
        let s = self.syms.get(i).filter(|s| s.sig_len != 0)?;
        Some(self.sigs[i].get_or_init(|| Box::new(self.decode_at(self.sig_blob, s.sig_off, s.sig_len).expect("valid std sig"))))
    }
    #[inline]
    pub(crate) fn plan(&self, i: usize) -> Option<Arc<Plan>> {
        if let Some(p) = self.plans.get(i) { return Some(p.clone()) }
        let s = self.syms.get(i).filter(|s| s.plan_len != 0)?;
        Some(self.plans[i].get_or_init(|| Arc::new(self.decode_at(self.plan_blob, s.plan_off, s.plan_len).expect("valid std plan"))).clone())
    }
    #[inline]
    pub(crate) fn impls_of(&self, trait_sym: SymId, owner: Option<SymId>) -> impl Iterator<Item = SymId> + 'static {
        let mask = self.impls_of_idx.len() - 1;
        let mut key = owner.map_or(u32::MAX, |s| s.0);
        loop {
            let mut i = impl_hash(trait_sym.0, key) & mask;
            loop {
                let [t, receiver, start, len] = self.impls_of_idx.get(i).unwrap();
                if t == 0 { break; }
                if t == trait_sym.0 && receiver == key {
                    return self.impl_syms.range(start as usize, len as usize);
                }
                i = (i + 1) & mask;
            }
            // An unlisted concrete `&X`/`&mut X` falls back to blanket `&T`/`&mut T`, then blanket `T`.
            if key == 0 || key == u32::MAX { return self.impl_syms.range(0, 0); }
            key = if key & REF_TAG != 0 && key != REF_TAG {
                REF_TAG
            } else if key & REF_MUT_TAG != 0 && key != REF_MUT_TAG {
                REF_MUT_TAG
            } else { 0 };
        }
    }
    #[inline]
    pub(crate) fn traits_with(&self, name: &str) -> impl Iterator<Item = SymId> + 'static {
        let mask = self.methods.len() - 1;
        let mut i = crate::lex::hash(name.as_bytes()) as usize & mask;
        let r = loop {
            let (sid, start, len) = self.methods.get(i).unwrap();
            if len == 0 { break (0, 0) }
            if str_at(self.str_bytes, self.str_ends, sid).ok() == Some(name) { break (start as usize, len as usize) }
            i = (i + 1) & mask;
        };
        self.method_traits.range(r.0, r.1)
    }
    #[inline]
    pub(crate) fn written_traits(&self, i: usize) -> WrittenTraits {
        let Some(pw) = self.written.get(i).filter(|w| w.custom != 0) else { return WrittenTraits::default() };
        WrittenTraits { custom: pw.custom, special: pw.special, needs: self.written_needs.get(pw.needs_idx as usize).unwrap_or([u32::MAX; Known::NAMES.len()]) }
    }
    #[inline]
    pub(crate) fn lib_sig(&self, i: usize) -> Option<&Sig> {
        if let Some(sig) = self.lib_sigs.get(i) { return Some(sig) }
        self.lib_sig_slow(i)
    }
    #[cold]
    #[inline(never)]
    fn lib_sig_slow(&self, i: usize) -> Option<&Sig> {
        let f = self.lib_syms.get(i).filter(|f| f.sig_len != 0)?;
        Some(self.lib_sigs[i].get_or_init(|| Box::new(self.decode_at(self.lib_sig_blob, f.sig_off, f.sig_len).expect("valid lib sig"))))
    }
    #[inline]
    pub(crate) fn lib_ir(&self, i: usize) -> Option<Lowered> {
        let f = self.lib_syms.get(i).filter(|f| f.ir_len != 0)?;
        self.decode_at(self.lib_ir_blob, f.ir_off, f.ir_len).ok()
    }
}

// ------------------------------------------------------------ Build-time generator

#[inline]
fn impl_hash(tr: u32, tag: u32) -> usize {
    (tr.wrapping_mul(0x9e3779b9) ^ tag.wrapping_mul(0x85ebca6b)) as usize
}

pub(crate) const REF_TAG: u32 = 1 << 29;
pub(crate) const REF_MUT_TAG: u32 = 1 << 28;

// Match Types::impl_owner. Aliases, parameters and associated types stay
// candidates for every receiver. One level of `&`/`&mut` is keyed by its
// pointee so `&Path`, `&str`, `&Vec<T>`, etc. do not collide.
fn impl_tag_flat(sigs: &Sigs, ty: &Type) -> u32 {
    let named = |name: &str| match sigs.lookup(name.strip_prefix("::").unwrap_or(name)) {
        Some((id, Sig::Struct(_))) => id.0 | STD,
        _ => 0,
    };
    let kind = match ty {
        Type::Prim(p) => return *p as u32 + 1,
        Type::Named(n) => return named(n),
        Type::Of(o) => return named(&o.name),
        Type::Vec(_) => Kind::Vec, Type::Array(_) => Kind::Array, Type::Slice(_) => Kind::Slice,
        Type::Ref(..) => Kind::Ref, Type::RefMut(..) => Kind::RefMut, Type::String => Kind::String,
        Type::Str => Kind::Str, Type::Option(_) => Kind::Option, Type::Result(_) => Kind::Result,
        Type::Fault(_) => Kind::Fault, Type::Tuple(_) => Kind::Tuple,
        _ => return 0,
    };
    256 + kind as u32
}

fn impl_tag(sigs: &Sigs, ty: &Type) -> u32 {
    match ty {
        Type::Ref(_, inner) => REF_TAG | impl_tag_flat(sigs, inner),
        Type::RefMut(_, inner) => REF_MUT_TAG | impl_tag_flat(sigs, inner),
        _ => impl_tag_flat(sigs, ty),
    }
}

fn sym_is_global(s: SymId) -> bool { is_std(s) || s.0 < crate::LIBRARY }

fn type_is_self_contained(t: &Type, n_closures: usize) -> bool {
    let mut ok = true;
    t.walk_if(&mut |ty| {
        match ty {
            Type::Hidden(h) if !sym_is_global(h.0) || !h.1.iter().all(|a| type_is_self_contained(a, n_closures)) => ok = false,
            Type::Closure(n) if *n <= u32::MAX - FEW || (u32::MAX - *n) as usize >= n_closures => ok = false,
            _ => {}
        }
        ok
    });
    ok
}
fn plan_is_self_contained(p: &Plan) -> bool {
    let nc = p.closures.len();
    p.calls.iter().all(|c| sym_is_global(c.sym) && c.env.iter().all(|t| type_is_self_contained(t, nc)))
        && p.closures.iter().all(|cl| cl.params.iter().all(|t| type_is_self_contained(t, nc)) && type_is_self_contained(&cl.ret, nc))
        && p.decls.iter().all(|t| type_is_self_contained(t, nc))
}
fn lowered_is_self_contained(low: &Lowered, expected: SymId) -> bool {
    low.ir.sym == expected && low.callees.iter().chain(&low.uses).all(|&s| sym_is_global(s))
        && low.ir.insts.iter().all(|i| !matches!(i, Inst::Call { callee, .. } | Inst::FnAddr(callee) if !sym_is_global(*callee)))
        && low.ir.tables.iter().all(|t| t.funcs.iter().all(|&(_, s)| sym_is_global(s)))
}

fn encode_verified<T: for<'a> Codec<'a> + PartialEq>(enc: &mut Enc, val: &T, out: &mut Vec<u8>) -> Option<(u32, u32)> {
    val.enc(enc);
    let chunk = enc.take_buf();
    let mut d = Dec::new(&chunk, &enc.str_bytes, &enc.str_ends);
    if T::dec(&mut d).ok().as_ref() != Some(val) || !d.is_eof() { return None; }
    let off = out.len() as u32;
    out.extend_from_slice(&chunk);
    Some((off, chunk.len() as u32))
}

/// Prepare all `.pon` library files from source. Fails with formatted diagnostics pointing into
/// the offending `.pon` file if any file has a scan, type, check, or preparation error (u05).
pub fn generate_checked() -> Result<Vec<u8>, String> {
    generate_from(std_files(target_platform()), crate::library::LIB_SRC, crate::library::SORT_SRC)
}

/// Only for the CI comparison. No prepared reader is installed in
/// that process. Generate one target at a time because set_target is global.
#[doc(hidden)]
pub fn library_hashes(host: &[u8]) -> Result<String, String> {
    use pon_ir::Platform::{self, *};
    let mut out = String::new();
    for target in [MacArm64, MacX64, LinuxArm64, LinuxX64, WinX64] {
        let other;
        let bytes = if target == Platform::host() { host } else {
            crate::set_target(target);
            other = generate_checked();
            crate::set_target(Platform::host());
            other.as_deref().map_err(|e| format!("{target:?}: {e}"))?
        };
        let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
        out.push_str(&format!("{target:?} {} {hash:016x}\n", bytes.len()));
    }
    Ok(out)
}

fn generate_from(std_files: &[(&'static str, &str)], lib_src: &'static str, sort_src: &str) -> Result<Vec<u8>, String> {
    let (st, origins) = crate::instance::build_std_from(std_files).map_err(|e| e.join("\n"))?;
    let im = crate::instance::build_std_impls_live(&st.sigs, &st.known);
    let n = st.sigs.sym_count();
    let user_sigs = Sigs::default();
    let mut enc = Enc::with_std_index();
    let (mut sig_blob, mut plan_blob) = (Vec::with_capacity(262_144), Vec::with_capacity(262_144));
    let (mut pre_syms, mut errors) = (Vec::with_capacity(n), vec![]);

    for i in 0..n {
        let sym = SymId(i as u32 | STD);
        let (ns, ne, hash) = st.sigs.sym_meta(i);
        let name = &st.sigs.all_text()[ns as usize..ne as usize];
        let (sig_off, sig_len) = st.sigs.own_at(i).map_or((0, 0), |sig| {
            sig.enc(&mut enc);
            let chunk = enc.take_buf();
            let off = sig_blob.len() as u32;
            sig_blob.extend_from_slice(&chunk);
            (off, chunk.len() as u32)
        });
        let (plan_off, plan_len) = if let Some(sig @ Sig::Fn(FnSig { body: Some(body), .. })) = st.sigs.own_at(i) {
            let orig = origins.get(i).map_or(("std.pon", 1), |o| (o.file, o.line));
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| user_sigs.template_sig(sym, sig))) {
                Ok(Some(Ok(plan))) if plan_is_self_contained(&plan) => match encode_verified(&mut enc, &plan, &mut plan_blob) {
                    Some(span) => span,
                    None => { errors.push(format!("error[prepare]: failed to encode plan for `{name}`\n --> {}:{}", orig.0, orig.1)); (0, 0) }
                },
                Ok(Some(Ok(_))) => { errors.push(format!("error[prepare]: plan for `{name}` is not self-contained\n --> {}:{}", orig.0, orig.1)); (0, 0) }
                Ok(Some(Err(diags))) => {
                    for d in &diags { errors.push(crate::instance::format_pon_diag(orig.0, orig.1, body.col, &body.text, d)); }
                    (0, 0)
                }
                Ok(None) => { errors.push(format!("error[prepare]: `{name}` could not be checked\n --> {}:{}", orig.0, orig.1)); (0, 0) }
                Err(_) => { errors.push(format!("error[prepare]: compiler panicked checking `{name}`\n --> {}:{}", orig.0, orig.1)); (0, 0) }
            }
        } else { (0, 0) };
        let (head_off, head_len) = st.sigs.own_at(i).and_then(|sig| header::prepare(sig, name, &user_sigs, &mut enc, &mut plan_blob)).unwrap_or_default();
        pre_syms.push(PreSym { name_start: ns, name_end: ne, hash, sig_off, sig_len, plan_off, plan_len, head_off, head_len });
    }

    let mut impl_pairs: Vec<(u32, Vec<SymId>)> = im.of.into_iter().map(|(k, v)| (k.0, v)).collect();
    impl_pairs.sort_by_key(|x| x.0);
    // Form the lists here, in declaration order. Looking up one receiver in a
    // running compiler must not visit the impls of every other library type.
    let mut groups = vec![];
    let mut impl_syms = vec![];
    for (k, v) in impl_pairs {
        let tagged: Vec<_> = v.iter().map(|&sym| {
            let tag = match st.sigs.own_at((sym.0 - STD) as usize) {
                Some(Sig::Impl(i)) => impl_tag(&st.sigs, &i.around.this),
                _ => 0,
            };
            (sym, tag)
        }).collect();
        let mut keys: Vec<_> = tagged.iter().map(|&(_, tag)| tag).collect();
        keys.push(u32::MAX);
        keys.sort_unstable();
        keys.dedup();
        for key in keys {
            let start = impl_syms.len();
            for &(sym, tag) in &tagged {
                if key == u32::MAX || tag == 0 || key == tag
                    || tag == REF_TAG && key & REF_TAG != 0
                    || tag == REF_MUT_TAG && key & REF_MUT_TAG != 0 {
                    impl_syms.push(sym);
                }
            }
            groups.push([k, key, start as u32, (impl_syms.len() - start) as u32]);
        }
    }
    let mut impls_of_idx = vec![[0u32; 4]; (groups.len() * 2).next_power_of_two()];
    let mask = impls_of_idx.len() - 1;
    for group in groups {
        let mut i = impl_hash(group[0], group[1]) & mask;
        while impls_of_idx[i][0] != 0 { i = (i + 1) & mask; }
        impls_of_idx[i] = group;
    }

    let mut method_pairs: Vec<(Box<str>, Vec<SymId>)> = im.methods.into_iter().collect();
    method_pairs.sort_by(|a, b| a.0.cmp(&b.0));
    // A miss is common here. Probe by name instead of decoding strings at each binary search step.
    let mut methods = vec![(0u32, 0u32, 0u32); (2 * method_pairs.len()).next_power_of_two()];
    let mut method_traits = vec![];
    let mask = methods.len() - 1;
    for (k, v) in method_pairs {
        let sid = enc.intern_str(&k);
        let mut i = crate::lex::hash(k.as_bytes()) as usize & mask;
        while methods[i].2 != 0 { i = (i + 1) & mask }
        methods[i] = (sid, method_traits.len() as u32, v.len() as u32);
        method_traits.extend(v);
    }

    let (mut written, mut written_needs) = (Vec::with_capacity(n), vec![]);
    for wt in &im.std_written {
        if wt.custom == 0 { written.push(PreWritten { custom: 0, special: 0, needs_idx: u16::MAX }); }
        else { written.push(PreWritten { custom: wt.custom, special: wt.special, needs_idx: written_needs.len() as u16 }); written_needs.push(wt.needs); }
    }

    let lib = crate::library::build_library_checked(lib_src).map_err(|e| e.join("\n"))?;
    let (mut lib_sig_blob, mut lib_ir_blob) = (Vec::with_capacity(8192), Vec::with_capacity(65536));
    let mut lib_syms = Vec::with_capacity(crate::library::NAMES.len());
    for (k, &name) in crate::library::NAMES.iter().enumerate() {
        let sym = SymId(k as u32);
        let (sig_off, sig_len) = lib.items.get(k).map_or((0, 0), |it| {
            it.sig.enc(&mut enc);
            let chunk = enc.take_buf();
            let off = lib_sig_blob.len() as u32;
            lib_sig_blob.extend_from_slice(&chunk);
            (off, chunk.len() as u32)
        });
        let (ir_off, ir_len) = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::library::function_checked(&lib, sort_src, sym))) {
            Ok(Ok(low)) if lowered_is_self_contained(&low, sym) => match encode_verified(&mut enc, &low, &mut lib_ir_blob) {
                Some(span) => span,
                None => { errors.push(format!("error[prepare]: failed to encode IR for library function `{name}`")); (0, 0) }
            },
            Ok(Ok(_)) => { errors.push(format!("error[prepare]: IR for library function `{name}` is not self-contained")); (0, 0) }
            Ok(Err(es)) => { errors.extend(es); (0, 0) }
            Err(_) => { errors.push(format!("error[prepare]: compiler panicked lowering library function `{name}`")); (0, 0) }
        };
        lib_syms.push(PreLibFn { sig_off, sig_len, ir_off, ir_len });
    }
    if !errors.is_empty() { return Err(errors.join("\n")); }

    let (copies, generic, copy_data) = copies::prepare(&st.sigs, &mut enc);
    let [box_sym, cell_sym, pointer_sym] = ["Box", "RefCell", "FnPointer"].map(|n| st.sigs.lookup(n).map_or(SymId(0), |f| SymId(f.0.0 | STD)));
    let (str_bytes, str_ends) = (std::mem::take(&mut enc.str_bytes), std::mem::take(&mut enc.str_ends));
    let (slots_raw, syms_raw) = (LeTable::encode(st.sigs.all_slots()), LeTable::encode(&pre_syms));
    let (impls_of_idx_raw, impl_syms_raw) = (LeTable::encode(&impls_of_idx), LeTable::encode(&impl_syms));
    let (methods_raw, method_traits_raw) = (LeTable::encode(&methods), LeTable::encode(&method_traits));
    let (written_raw, written_needs_raw) = (LeTable::encode(&written), LeTable::encode(&written_needs));
    let lib_syms_raw = LeTable::encode(&lib_syms);
    let file = PreFile {
        magic: MAGIC, source_hash: source_hash(), source_lens: source_lens(enc.text),
        str_bytes: Blob(&str_bytes), str_ends: Blob(&str_ends), sym_text: Blob(st.sigs.all_text().as_bytes()),
        slots: Blob(&slots_raw), syms: Blob(&syms_raw), known: st.known, calls: st.calls, operators: st.operators,
        sized: st.sized, box_sym, cell_sym, pointer_sym, impls_of_idx: Blob(&impls_of_idx_raw), impl_syms: Blob(&impl_syms_raw),
        methods: Blob(&methods_raw), method_traits: Blob(&method_traits_raw), written: Blob(&written_raw),
        written_needs: Blob(&written_needs_raw), lib_named_count: lib.items.len() as u32, lib_syms: Blob(&lib_syms_raw),
        sig_blob: Blob(&sig_blob), plan_blob: Blob(&plan_blob), lib_sig_blob: Blob(&lib_sig_blob), lib_ir_blob: Blob(&lib_ir_blob),
        copies: Blob(&copies), generic: Blob(&generic), copy_data: Blob(&copy_data),
    };
    let mut final_enc = Enc::new();
    file.enc(&mut final_enc);
    Ok(final_enc.buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::written::Few;

    fn roundtrip<T: for<'a> Codec<'a> + PartialEq + std::fmt::Debug>(val: &T) {
        let mut e = Enc::with_std_index();
        val.enc(&mut e);
        let mut d = Dec::new(&e.buf, &e.str_bytes, &e.str_ends);
        assert_eq!(&T::dec(&mut d).expect("decode"), val);
        assert!(d.is_eof());
    }

    #[test]
    fn codec_writer_and_reader_match_all_variants() {
        for p in [Prim::Unit, Prim::Bool, Prim::I32, Prim::U32, Prim::I64, Prim::U64, Prim::Usize, Prim::I8, Prim::U8, Prim::I16, Prim::U16, Prim::F64, Prim::Isize, Prim::Char, Prim::F32, Prim::I128, Prim::U128, Prim::Never] { roundtrip(&p); }
        for f in [Form::Plain, Form::Tuple, Form::Named] { roundtrip(&f); }
        for c in [Calls::Shared, Calls::Changing, Calls::Once] { roundtrip(&c); }
        for k in [Kind::Array, Kind::Slice, Kind::Ref, Kind::RefMut, Kind::Vec, Kind::Str, Kind::RefStr, Kind::String, Kind::Fault, Kind::Tuple, Kind::Option, Kind::Result] { roundtrip(&k); }
        for h in [Hold::Ref, Hold::Mut, Hold::Value] { roundtrip(&h); }
        for t in [Ty::Unit, Ty::Bool, Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::F32, Ty::F64] { roundtrip(&t); }
        for op in [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem, BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr] { roundtrip(&op); }
        for op in [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge] { roundtrip(&op); }
        for op in [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round] { roundtrip(&op); }
        for c in CFn::ALL { roundtrip(&c); }
        for l in [Len::Value(42), Len::Text("N".into()), Len::Param(1), Len::Open] { roundtrip(&l); }
        for cv in [ConstValue::Bits(0xdead_beef), ConstValue::Text("abc".into())] { roundtrip(&cv); }

        let tr = TraitRef { name: "Iter".into(), lives: vec![1, 2], args: vec![Type::Prim(Prim::I32)], assoc: vec![("Item".into(), Type::Param(0))] };
        for ty in [
            Type::Prim(Prim::F64), Type::Named("Foo".into()), Type::Of(Box::new(Of { name: "Map".into(), lives: vec![2], args: vec![Type::Param(0)] })),
            Type::Param(3), Type::Assoc(Box::new((Type::Param(0), Some(tr.clone()), "Item".into()))), Type::Opaque(1),
            Type::Hidden(Box::new((SymId(STD | 5), vec![Type::Prim(Prim::U8)], 0))), Type::Array(Box::new((Type::Prim(Prim::U8), Len::Value(16)))),
            Type::Slice(Box::new(Type::Prim(Prim::I32))), Type::Ref(2, Box::new(Type::Str)), Type::RefMut(1, Box::new(Type::String)),
            Type::Vec(Box::new(Type::Prim(Prim::Bool))), Type::String, Type::Str, Type::Tuple(vec![Type::Prim(Prim::I8), Type::Prim(Prim::U8)].into_boxed_slice()),
            Type::Option(Box::new(Type::Prim(Prim::Char))), Type::Result(Box::new((Type::Prim(Prim::Unit), Type::Fault(2)))), Type::Fault(1),
            Type::Open, Type::Closure(u32::MAX), Type::Pointer(Box::new(tr.clone())), Type::Dyn(Box::new((tr.clone(), 127, vec!["Send".into()], Default::default()))), Type::Number(Box::new(Len::Param(2))),
        ] { roundtrip(&ty); }
        roundtrip(&Body { text: STD_TEXT[..64.min(STD_TEXT.len())].into(), col: 4 });
        roundtrip(&Body { text: "fn synthetic_inline() { 1 }".into(), col: 0 });

        let gen_ = Arc::new(Generics {
            lives: vec!["a".into()], types: vec!["T".into()], numbers: vec![(1, Prim::Usize)],
            bounds: vec![Bound { ty: Type::Param(0), of: tr.clone() }], loose: vec![Type::Param(0)],
            outlives: vec![(2, 1)], lasting: vec![(Type::Param(0), 2)], defaults: crate::written::Few(Some(Box::new(vec![(0, Type::String)]))), opaque: vec![vec![tr.clone()]], exact: 1, around: None,
        });
        let around = Arc::new(Around { gen_: (*gen_).clone(), this: Type::Param(0), of: Some(tr.clone()) });
        let fnsig = FnSig { params: vec![Type::Param(0)], ret: Type::Prim(Prim::Bool), has_self: true, danger: true, typed: true, generics: Some(gen_.clone()), body: Some(Arc::new(Body { text: "fn f() {}".into(), col: 2 })), fixed: Some(Arc::new(Fixed { text: "const fn f() {}".into(), constant: true })), tracked: true };
        for sig in [
            Sig::Fn(fnsig.clone()),
            Sig::Struct(StructSig { fields: vec![FieldSig { name: "x".into(), ty: Type::Prim(Prim::I32), open: crate::OPEN, plain_prim: true }], variants: Some(vec![VariantSig { name: "A".into(), form: Form::Plain, fields: vec![], number: Some(ConstValue::Bits(1)), usual: true }]), form: Form::Named, derives: 5, numbers: Prim::U8, repr: 3, generics: Some(gen_.clone()), clone_at: (1, 10) }),
            Sig::Const(ConstSig { ty: Type::Prim(Prim::Usize), value: ConstValue::Bits(7), place: true, at: (1, 2) }),
            Sig::Trait(TraitSig { around: around.clone(), supers: vec![tr.clone()], assoc: vec![AssocSig { name: "Item".into(), bounds: vec![tr.clone()], loose: true, lives: vec![1], own: None }], methods: vec![MethodSig { name: "next".into(), sig: fnsig, default: true }], families: Few::default() }),
            Sig::Impl(ImplSig { around, of: tr, danger: true, assoc: vec![("Item".into(), Type::Prim(Prim::I32))], methods: vec!["next".into()], families: Few::default(), types: Few::default() }),
            Sig::Alias(AliasSig { generics: Some(gen_), ty: Type::Prim(Prim::U64) }),
            Sig::Use("std::collections::BTreeMap".into()),
        ] { roundtrip(&sig); }

        roundtrip(&Plan {
            calls: vec![Planned { key: 7, sym: SymId(STD | 3), env: vec![Type::Param(0)], stars: 2, borrow: Some(Kind::RefMut) }],
            closures: vec![Kept { params: vec![Type::Prim(Prim::I32)], ret: Type::Prim(Prim::Bool), keeps: vec![Keep { root: 1, steps: vec![0, 2], how: Hold::Mut, at: (10, 20), node: 5, decl: 2 }], kind: Calls::Changing, fixed: false }],
            decls: vec![Type::Prim(Prim::Usize)], ifs: vec![(3, [1, 0, 2, 1])], lasting: vec![(3, 9, true)], behind: vec![(4, 5)], again: true,
        });

        let (pos, v) = (Pos { line: 12, col: 34 }, Value(0));
        let insts = vec![
            Inst::Const { ty: Ty::I64, bits: 99 }, Inst::Checked, Inst::Get(Local(1)), Inst::Set(Local(1), v),
            Inst::Bin { op: BinOp::Add, ty: Ty::I32, a: v, b: v, trap: true, pos }, Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: v, b: v },
            Inst::Not { ty: Ty::Bool, a: v }, Inst::Neg { ty: Ty::I32, a: v, trap: false, pos }, Inst::Cast { from: Ty::I32, to: Ty::F64, a: v },
            Inst::Float { op: FloatOp::Sqrt, ty: Ty::F64, a: v }, Inst::Call { caller: Pos::default(), callee: SymId(5), args: vec![v].into(), ret: Ty::Unit }, Inst::FnAddr(SymId(6)),
            Inst::CallAt { args: vec![v].into(), ret: Ty::I32 }, Inst::CallC { f: CFn::Stdin, args: vec![] }, Inst::SlotAddr(SlotId(0)),
            Inst::StrAddr(0), Inst::TableAddr(0), Inst::Load { ty: Ty::U8, addr: v, off: -16 }, Inst::Store { ty: Ty::Usize, addr: v, off: 8, a: v },
            Inst::Copy { to: v, from: v, size: 16, align: 8 }, Inst::Bounds { index: v, len: v, pos }, Inst::PrintStr(0),
            Inst::PrintVal { ty: Ty::I32, a: v }, Inst::PrintFixed { a: v, digits: 2 }, Inst::PrintBytes { addr: v, len: v },
            Inst::Format { ty: Ty::F64, a: v, debug: true, buf: v }, Inst::FormatFixed { a: v, digits: 3, buf: v }, Inst::PanicBytes { addr: v, len: v, pos },
        ];
        let terms = [Term::Jump(BlockId(1)), Term::Branch { cond: v, then: BlockId(2), els: BlockId(3) }, Term::Return(Some(v)), Term::Panic { msg: 0, pos }, Term::Unreachable];
        roundtrip(&Lowered {
            ir: IrFn {
                raw_access: false, sym: SymId(7), locals: vec![Ty::Usize, Ty::I32], param_count: 1, ret: Ty::I32, insts,
                blocks: terms.into_iter().enumerate().map(|(i, term)| Block { start: 0, end: 0, term, loop_depth: i as u32 }).collect(),
                slots: vec![Slot { size: 32, align: 8 }], promises: vec![Promise { param: 0, size: 8, unique: true, out: false }], mixes: false,
                strs: vec!["hello".into()], tables: vec![Arc::new(Table { writable: vec![], bytes: vec![1, 2, 3, 4], links: vec![0], funcs: vec![(8, SymId(2))] })],
            },
            callees: vec![SymId(5), SymId(6)], uses: vec![SymId(1)],
        });
        assert_eq!(Type::dec(&mut Dec::new(&[255], &[], &[])), Err(PreErr::BadTag));
        assert_eq!(u32::dec(&mut Dec::new(&[], &[], &[])), Err(PreErr::Eof));
    }

    #[test]
    fn prepared_library_equals_live_source() {
        let blob = generate_checked().expect("prepared library must build cleanly");
        eprintln!("pre_lib: {} bytes", blob.len());
        assert!(generate_checked().unwrap() == blob, "library generation must be deterministic");

        let leaked: &'static [u8] = Box::leak(blob.into_boxed_slice());
        let mut changed = STD_TEXT.as_bytes().to_vec();
        changed[0] ^= 1;
        assert!(matches!(PreLib::load(leaked, version(&changed)), Err(PreErr::StaleSource)));
        let pre = PreLib::load(leaked, source_hash()).expect("load prepared library");
        assert_eq!(pre.source_hash_val, source_hash());

        let st = crate::instance::build_std_live();
        let im = crate::instance::build_std_impls_live(&st.sigs, &st.known);
        let user_sigs = Sigs::default();
        assert_eq!((pre.sym_count(), &pre.known, pre.calls, &pre.operators, pre.sized), (st.sigs.sym_count(), &st.known, st.calls, &st.operators, st.sized));
        for i in 0..st.sigs.sym_count() {
            let sym = SymId(i as u32 | STD);
            let (ns, ne, hash) = st.sigs.sym_meta(i);
            let name = &st.sigs.all_text()[ns as usize..ne as usize];
            assert_eq!(pre.name_at(i), name);
            assert_eq!(pre.by_sym.get(i).copied().flatten(), st.known.iter().position(|&s| s == sym).map(|k| Known::ALL[k]));
            if !name.contains("::{") { assert_eq!(pre.find(name.as_bytes(), hash), Some(i), "find {name}"); }
            assert_eq!(pre.sig(i), st.sigs.own_at(i), "sig {name}");
            assert_eq!(pre.written_traits(i), im.std_written[i], "written_traits {name}");
            if matches!(st.sigs.own_at(i), Some(Sig::Fn(FnSig { body: Some(_), .. }))) {
                assert_eq!(*pre.plan(i).expect("plan"), user_sigs.template_live(sym).unwrap().unwrap(), "plan {name}");
            }
        }
        for (&t, live) in &im.of {
            assert_eq!(pre.impls_of(t, None).collect::<Vec<_>>(), *live);
            let owners: Vec<_> = live.iter().map(|sym| {
                let Some(Sig::Impl(i)) = pre.sig((sym.0 - STD) as usize) else { panic!("bad impl") };
                impl_tag(&st.sigs, &i.around.this)
            }).collect();
            for &owner in owners.iter().chain([&0, &255, &(REF_TAG | 255), &(REF_MUT_TAG | 255)]) {
                let expected: Vec<_> = live.iter().zip(&owners)
                    .filter_map(|(&sym, &tag)| (tag == 0 || tag == owner
                        || tag == REF_TAG && owner & REF_TAG != 0
                        || tag == REF_MUT_TAG && owner & REF_MUT_TAG != 0).then_some(sym)).collect();
                assert_eq!(pre.impls_of(t, Some(SymId(owner))).collect::<Vec<_>>(), expected);
            }
        }
        for (m, live) in &im.methods { assert_eq!(pre.traits_with(m).collect::<Vec<_>>(), *live); }

        let lib = crate::library::library_live();
        assert_eq!(pre.lib_named_count, lib.items.len());
        for (k, &name) in crate::library::NAMES.iter().enumerate() {
            assert_eq!(pre.lib_sig(k), lib.items.get(k).map(|it| &it.sig), "lib sig {name}");
            assert_eq!(pre.lib_ir(k).unwrap(), crate::library::function_live(SymId(k as u32)).unwrap(), "lib ir {name}");
        }

        assert!(matches!(PreLib::load(leaked, source_hash() ^ 1), Err(PreErr::StaleSource)));
        let pre_s = Box::leak(Box::new(pre));
        let mut ordinary = PreLib::load(leaked, source_hash()).unwrap();
        // Disable just the closed copies, keeping the same signatures and plans.
        ordinary.copies = LeTable::from_blob(&[]).unwrap();
        ordinary.generic = LeTable::from_blob(&[]).unwrap();
        let ordinary = Box::leak(Box::new(ordinary));
        copies::compare(pre_s, ordinary);


        let compile_all = |mode: Option<&'static PreLib>, src: &str| -> Result<Vec<IrFn>, Vec<pon_ir::Diag>> {
            TEST_OVERRIDE.with(|c| c.set(Some(mode)));
            let res = (|| {
                let items = crate::scan(src)?;
                let mut sigs = Sigs::new();
                for it in &items { let s = sigs.intern(&it.name); sigs.set(s, Some(it.sig.clone())); }
                let (mut funcs, mut diags) = (vec![], vec![]);
                for it in &items {
                    match crate::lower_fn(&src[it.start as usize..it.end as usize], it, &sigs) {
                        Ok(low) => if it.is_fn() { funcs.push(low.ir); },
                        Err(ds) => diags.extend(ds),
                    }
                }
                if !diags.is_empty() { return Err(diags); }
                assert!(crate::complete(&mut funcs, &sigs).is_none());
                Ok(funcs)
            })();
            TEST_OVERRIDE.with(|c| c.set(None));
            res
        };

        // Looking up a user function must not decode the library function of the same name.
        let cold = Box::leak(Box::new(PreLib::load(leaked, source_hash()).unwrap()));
        let ptr = cold.find(b"ptr_eq", crate::lex::hash(b"ptr_eq")).unwrap();
        let src = "fn ptr_eq<T>(x: T) -> T { x } fn main() { let _ = ptr_eq(1i32); }";
        assert_eq!(compile_all(Some(cold), src).unwrap(), compile_all(None, src).unwrap());
        assert!(cold.sigs.get(ptr).is_none());

        // Exercises core std, collections, process, io, extras, shared (Rc/RefCell), and own names matching extended items
        let valid_programs = [
            r#"
                use std::collections::{BTreeMap, HashMap, BinaryHeap, VecDeque};
                use std::rc::Rc; use std::cell::RefCell; use std::marker::PhantomData;
                use std::io::{self, BufRead};
                fn main() {
                    let mut bm: BTreeMap<String, i32> = BTreeMap::new(); bm.insert("a".to_string(), 1);
                    let mut hm: HashMap<i32, i32> = HashMap::new(); hm.insert(3, 4);
                    let mut v = vec![3i32, 1, 2]; v.sort();
                    let r = Rc::new(RefCell::new(i32::from_str_radix("1f", 16).unwrap()));
                    *r.borrow_mut() += v.chunk_by(|a, b| a == b).count() as i32;
                    let _p: PhantomData<i32> = PhantomData;
                    let _a = std::env::args().count();
                    let _s = io::stdin().lock().lines().count();
                    let mut h = BinaryHeap::new(); h.push(*r.borrow());
                    let mut d = VecDeque::new(); d.push_back(h.pop().unwrap());
                    let b: Box<dyn std::fmt::Display> = Box::new(d.pop_front().unwrap());
                    println!("{} {} {}", b, bm.len(), hm.len());
                }
            "#,
            // User program defining its own names matching extended library items (Rc, Cell, Ref, args, stdin, Read)
            r#"
                struct Rc(i32); struct Cell(i32); struct Ref(i32);
                trait Read { fn read_val(&self) -> i32; }
                impl Read for Rc { fn read_val(&self) -> i32 { self.0 } }
                fn args() -> i32 { 7 }
                fn stdin() -> Cell { Cell(args()) }
                fn main() { let r = Rc(stdin().0); let f = Ref(r.read_val()); println!("{}", f.0); }
            "#,
        ];
        for src in valid_programs {
            let live = compile_all(None, src).expect("live");
            assert_eq!(compile_all(Some(pre_s), src).expect("prepared"), live);
        }
        // These change global answers even for a body with no arguments.
        for src in [
            r#"trait Local { fn to_string(&self) -> i32; } fn main() { println!("{:?}", std::time::Duration::from_secs(3).checked_sub(std::time::Duration::from_millis(1))); }"#,
            r#"struct W; impl std::fmt::Write for W { fn write_str(&mut self, _: &str) -> std::fmt::Result { Ok(()) } } fn main() { println!("{:?}", "x".parse::<i32>()); }"#,
            r#"struct W; impl std::io::Write for W { fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { Ok(b.len()) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } } fn main() { println!("{:?}", "x".parse::<i32>()); }"#,
        ] {
            let expected = compile_all(Some(ordinary), src).expect("ordinary");
            assert_eq!(compile_all(Some(pre_s), src).expect("prepared"), expected, "{src}");
        }
        // User copies before, between and after library calls. Vary the
        // shadowed names, impls and imported methods independently.
        let mut seed = 7u32;
        for _ in 0..32 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let mut src = String::from("struct Mine(u32); fn id<T>(x:T)->T{x} ");
            for (i, item) in [
                "struct Formatter(u32);", "fn fmt_ready() {}", "fn args() {}",
                "use std::fmt::Write;", "use std::collections::HashMap;",
                "impl std::fmt::Display for Mine { fn fmt(&self, f:&mut std::fmt::Formatter<'_>)->std::fmt::Result { write!(f, \"{}\", self.0) } }",
                "trait Local { fn len(&self)->usize; } impl Local for String { fn len(&self)->usize { 7 } }",
            ].iter().enumerate() {
                if seed >> i & 1 != 0 { src.push_str(item) }
            }
            src.push_str(r#"fn main() { let x=id(1u32); println!("{}",x); let y=id(true); let s=format!("{}",y); let _=id(s); }"#);
            let expected = compile_all(Some(ordinary), &src);
            assert_eq!(compile_all(Some(pre_s), &src), expected, "{src}");
        }
        for bad in [
            "use std::collections::BTreeMap;\nstruct NoOrd(i32);\nfn main() { let mut m: BTreeMap<NoOrd, i32> = BTreeMap::new(); m.insert(NoOrd(1), 2); }\n",
            "use std::collections::HashMap;\nstruct NoHash(i32);\nfn main() { let mut m: HashMap<NoHash, i32> = HashMap::new(); m.insert(NoHash(1), 2); }\n",
            "fn main() { let v = vec![1.0f64, 2.0]; v.clone().sort(); }\n",
            "fn main() { let x: Box<i32> = Box::new(\"hi\"); let _ = x; }\n",
            "fn f(_x: &dyn Ord) {}\nfn main() {}\n",
        ] {
            let live = compile_all(None, bad).unwrap_err();
            assert!(!live.is_empty());
            assert_eq!(compile_all(Some(pre_s), bad).unwrap_err(), live, "{bad}");
        }
    }

    #[test]
    fn fault_in_pon_library_reports_file_line_and_message() {
        let needle = "pub fn first_key_value(&self) -> Option<(&K, &V)> where K: Ord {";
        let orig = crate::instance::STD_FILES[1].1;
        let line = orig[..orig.find(needle).unwrap()].bytes().filter(|&b| b == b'\n').count() + 1;
        let loc = format!("collections.pon:{line}:");

        // Syntax error (missing `{`) in collections.pon (u05)
        let bad_syntax = orig.replacen(needle, "pub fn first_key_value(&self) -> Option<(&K, &V)> where K: Ord", 1);
        let mut files: Vec<(&'static str, &str)> = crate::instance::STD_FILES.to_vec();
        files[1] = (crate::instance::STD_FILES[1].0, &bad_syntax);
        let err = generate_from(&files, crate::library::LIB_SRC, crate::library::SORT_SRC).unwrap_err();
        assert!(err.contains(&loc) && err.contains("error["), "unexpected syntax err:\n{err}");

        // Type error inside a collections.pon function body (u05)
        let bad_type = orig.replacen(needle, &format!("{needle} let zz: i32 = true;"), 1);
        let mut files: Vec<(&'static str, &str)> = crate::instance::STD_FILES.to_vec();
        files[1] = (crate::instance::STD_FILES[1].0, &bad_type);
        let err = generate_from(&files, crate::library::LIB_SRC, crate::library::SORT_SRC).unwrap_err();
        assert!(err.contains(&loc) && err.contains("type-mismatch"), "unexpected type err:\n{err}");

        // Error in sort.pon
        let bad_sort = crate::library::SORT_SRC.replacen("{", "{ let zz: i32 = true;", 1);
        let err = generate_from(crate::instance::STD_FILES, crate::library::LIB_SRC, &bad_sort).unwrap_err();
        assert!(err.contains("sort.pon:") && err.contains("type-mismatch"), "unexpected sort err:\n{err}");
    }
}
