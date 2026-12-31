//! A slow, simple definition of what the representation means, for tests.
use crate::mem::{Memory, debug_text, text};
use crate::*;
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    /// Message as rustc words it, with its location.
    Panic(String, Loc),
    /// The step or call-depth limit was reached.
    Limit,
    /// The program ended itself with this code.
    Exit(i32),
    /// The function itself is wrong, such as reaching `Unreachable`.
    Broken(String),
}
impl Stop {
    /// A function with `#[track_caller]` has left it to this call to say where that was.
    pub(crate) fn seen_from(self, caller: Loc) -> Stop {
        match self { Stop::Panic(m, at) if at.pos == tovi_ir::Pos::CALLER && caller.pos != tovi_ir::Pos::default() => Stop::Panic(m, caller), s => s }
    }
}

/// What running code can change, for this interpreter and the one in `ir`.
pub struct State { pub stdout: String, pub stderr: String, pub steps: u64, pub mem: Memory, depth: u32, strs: HashMap<(SymId, u32), u64>, statics: HashMap<SymId, u64>, tables: HashMap<Arc<Table>, u64> }

pub struct Interp<'a> {
    pub funcs: &'a HashMap<SymId, Func>,
    pub state: State,
    /// Smallest and largest number that each value of a function is said to be, which is checked.
    pub claims: Option<&'a HashMap<SymId, Vec<(i128, i128)>>>,
}

/// What stands for the address of a function: no memory is there. All of them are below 1 << 56, as
/// addresses in real programs are, which the optimizer relies on.
const FUNCTIONS: u64 = 1 << 48;
pub fn fn_addr(sym: SymId) -> u64 { FUNCTIONS + 16 * sym.0 as u64 }
/// The function at the address that a `CallAt` got.
pub fn called(addr: Option<u64>) -> Result<SymId, Stop> {
    match addr {
        Some(a) if a >= FUNCTIONS && a % 16 == 0 && (a - FUNCTIONS) / 16 <= u32::MAX as u64 => Ok(SymId(((a - FUNCTIONS) / 16) as u32)),
        _ => Err(Stop::Broken(format!("call of the address {addr:?}"))),
    }
}

pub fn mask(ty: Ty, v: u64) -> u64 { if ty.bits() >= 64 { v } else { v & ((1 << ty.bits()) - 1) } }
/// The mathematical value of `bits` in `ty`.
pub fn wide(ty: Ty, bits: u64) -> i128 {
    match ty {
        Ty::I8 => bits as i8 as i128, Ty::I16 => bits as i16 as i128,
        Ty::I32 => bits as i32 as i128, Ty::I64 => bits as i64 as i128, _ => bits as i128,
    }
}
/// The same bits for every NaN, whose sign and payload nothing in Tovi can see.
pub fn same(ty: Ty, bits: u64) -> u64 {
    match ty {
        Ty::F64 if f64::from_bits(bits).is_nan() => f64::NAN.to_bits(),
        Ty::F32 if f32::from_bits(bits as u32).is_nan() => f32::NAN.to_bits() as u64,
        _ => bits,
    }
}
/// Is it true that `a op b`?
pub fn cmp(op: CmpOp, ty: Ty, a: u64, b: u64) -> bool {
    let o = match ty {
        Ty::F64 => f64::from_bits(a).partial_cmp(&f64::from_bits(b)),
        Ty::F32 => f32::from_bits(a as u32).partial_cmp(&f32::from_bits(b as u32)),
        _ => Some(wide(ty, a).cmp(&wide(ty, b))),
    };
    match (op, o) {
        (CmpOp::Ne, None) => true,
        (_, None) => false,
        (CmpOp::Eq, Some(o)) => o.is_eq(), (CmpOp::Ne, Some(o)) => o.is_ne(), (CmpOp::Lt, Some(o)) => o.is_lt(),
        (CmpOp::Le, Some(o)) => o.is_le(), (CmpOp::Gt, Some(o)) => o.is_gt(), (CmpOp::Ge, Some(o)) => o.is_ge(),
    }
}
/// What a cast from Usize to Usize says about the number: it is an address or a length. The optimizer relies on it.
pub fn promised(v: u64) -> u64 { assert!(v >> 63 == 0, "a cast promises that {v:#x} is an address or a length"); v }
/// Rust `as`.
pub fn cast(from: Ty, to: Ty, a: u64) -> u64 {
    match (from, to) {
        (Ty::F64, Ty::F64) | (Ty::F32, Ty::F32) => a,
        (Ty::F32, Ty::F64) => (f32::from_bits(a as u32) as f64).to_bits(),
        (Ty::F64, Ty::F32) => (f64::from_bits(a) as f32).to_bits() as u64,
        (Ty::F64, _) => {
            // Saturates at limits beyond those of every type, then again.
            let x = f64::from_bits(a) as i128;
            let (min, max) = limits(to);
            mask(to, x.clamp(min, max) as u64)
        }
        (Ty::F32, _) => {
            let x = f32::from_bits(a as u32) as i128;
            let (min, max) = limits(to);
            mask(to, x.clamp(min, max) as u64)
        }
        (_, Ty::F64) => (wide(from, a) as f64).to_bits(),
        (_, Ty::F32) => (wide(from, a) as f32).to_bits() as u64,
        _ => mask(to, wide(from, a) as u64),
    }
}
/// Smallest and largest value of an integer type.
pub fn limits(ty: Ty) -> (i128, i128) {
    if ty.is_signed() { (-(1i128 << (ty.bits() - 1)), (1i128 << (ty.bits() - 1)) - 1) } else { (0, (1i128 << ty.bits()) - 1) }
}
pub fn float(op: FloatOp, ty: Ty, a: u64) -> u64 {
    if ty == Ty::F32 {
        let x = f32::from_bits(a as u32);
        return match op {
            FloatOp::Sqrt => x.sqrt(), FloatOp::Abs => x.abs(), FloatOp::Floor => x.floor(),
            FloatOp::Ceil => x.ceil(), FloatOp::Trunc => x.trunc(), FloatOp::Round => x.round(),
        }.to_bits() as u64;
    }
    let x = f64::from_bits(a);
    match op {
        FloatOp::Sqrt => x.sqrt(), FloatOp::Abs => x.abs(), FloatOp::Floor => x.floor(),
        FloatOp::Ceil => x.ceil(), FloatOp::Trunc => x.trunc(), FloatOp::Round => x.round(),
    }.to_bits()
}
pub fn bit(op: BitOp, ty: Ty, a: u64) -> u64 {
    let bits = ty.bits();
    let x = mask(ty, a);
    match op {
        BitOp::LeadingZeros => (x.leading_zeros() - (64 - bits)) as u64,
        BitOp::TrailingZeros => if x == 0 { bits as u64 } else { x.trailing_zeros() as u64 },
        BitOp::CountOnes => x.count_ones() as u64,
        BitOp::SwapBytes => match bits {
            8 => x,
            16 => (x as u16).swap_bytes() as u64,
            32 => (x as u32).swap_bytes() as u64,
            _ => x.swap_bytes(),
        },
        BitOp::ReverseBits => x.reverse_bits() >> (64 - bits),
    }
}
pub fn rotate(left: bool, ty: Ty, a: u64, b: u64) -> u64 {
    let bits = ty.bits();
    let x = mask(ty, a);
    let n = (b as u32) & (bits - 1);
    if n == 0 { return x; }
    mask(ty, if left { (x << n) | (x >> (bits - n)) } else { (x >> n) | (x << (bits - n)) })
}
pub fn mul_hi(ty: Ty, a: u64, b: u64) -> u64 {
    let hi = if ty.is_signed() { ((wide(ty, a) * wide(ty, b)) >> ty.bits()) as u64 }
        else { ((a as u128 * b as u128) >> ty.bits()) as u64 };
    mask(ty, hi)
}
pub fn fma(ty: Ty, a: u64, b: u64, c: u64) -> u64 {
    if ty == Ty::F32 {
        f32::from_bits(a as u32).mul_add(f32::from_bits(b as u32), f32::from_bits(c as u32)).to_bits() as u64
    } else {
        f64::from_bits(a).mul_add(f64::from_bits(b), f64::from_bits(c)).to_bits()
    }
}
// dyld charges for the math imports even on a check that never folds a
// math call. Resolve libSystem's functions together on the first such call.
#[cfg(target_os = "macos")]
mod math {
    use std::ffi::{CStr, c_char, c_void};
    use std::sync::LazyLock;

    fn lookup(name: &CStr) -> *mut c_void {
        unsafe extern "C" { fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void; }
        const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
        // SAFETY: the name is terminated and libSystem stays loaded for the process.
        let ptr = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
        assert!(!ptr.is_null(), "missing libSystem function {name:?}");
        ptr
    }

    macro_rules! table {
        ($($ty:ty => [$($name:ident),+]),+ $(,)?) => {
            pub struct Math { $($(pub $name: $ty,)+)+ }
            pub static MATH: LazyLock<Math> = LazyLock::new(|| Math {
                // SAFETY: each group below gives the C prototype of its libm functions.
                $($($name: unsafe {
                    let name = CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).unwrap();
                    std::mem::transmute::<*mut c_void, $ty>(lookup(name))
                },)+)+
            });
        };
    }
    table! {
        extern "C" fn(f32) -> f32 => [sinf, cosf, tanf, expf, logf, log2f, log10f, asinf, acosf, atanf, sinhf, coshf, tanhf, asinhf, acoshf, exp2f, expm1f, log1pf, cbrtf],
        extern "C" fn(f32, f32) -> f32 => [powf, atan2f, hypotf],
        extern "C" fn(f64) -> f64 => [sin, cos, tan, exp, log, log2, log10, asin, acos, atan, sinh, cosh, tanh, asinh, acosh, exp2, expm1, log1p, cbrt],
        extern "C" fn(f64, f64) -> f64 => [pow, atan2, hypot],
    }
}

macro_rules! math {
    ($name:ident, $x:ident.$method:ident($($y:ident)?)) => {{
        #[cfg(target_os = "macos")]
        { (math::MATH.$name)($x $(, $y)?) }
        #[cfg(not(target_os = "macos"))]
        { $x.$method($($y)?) }
    }};
}

/// A pure C function, or None for the others.
pub fn pure(f: CFn, a: &[u64]) -> Option<u64> {
    if f.sig().1 == Ty::F32 {
        let x = f32::from_bits(*a.first()? as u32);
        let y = f32::from_bits(*a.get(1).unwrap_or(&0) as u32);
        return Some(match f {
            CFn::PowF => math!(powf, x.powf(y)),
            CFn::Atan2F => math!(atan2f, x.atan2(y)),
            CFn::SinF => math!(sinf, x.sin()),
            CFn::CosF => math!(cosf, x.cos()),
            CFn::TanF => math!(tanf, x.tan()),
            CFn::ExpF => math!(expf, x.exp()),
            CFn::LnF => math!(logf, x.ln()),
            CFn::Log2F => math!(log2f, x.log2()),
            CFn::Log10F => math!(log10f, x.log10()),
            CFn::AsinF => math!(asinf, x.asin()),
            CFn::AcosF => math!(acosf, x.acos()),
            CFn::AtanF => math!(atanf, x.atan()),
            CFn::SinhF => math!(sinhf, x.sinh()),
            CFn::CoshF => math!(coshf, x.cosh()),
            CFn::TanhF => math!(tanhf, x.tanh()),
            CFn::AsinhF => math!(asinhf, x.asinh()),
            CFn::AcoshF => math!(acoshf, x.acosh()),
            CFn::Exp2F => math!(exp2f, x.exp2()),
            CFn::ExpM1F => math!(expm1f, x.exp_m1()),
            CFn::Ln1pF => math!(log1pf, x.ln_1p()),
            CFn::CbrtF => math!(cbrtf, x.cbrt()),
            CFn::HypotF => math!(hypotf, x.hypot(y)),
            _ => return None,
        }.to_bits() as u64);
    }
    let x = f64::from_bits(*a.first()?);
    let y = f64::from_bits(*a.get(1).unwrap_or(&0));
    Some(match f {
        CFn::Pow => math!(pow, x.powf(y)),
        CFn::Atan2 => math!(atan2, x.atan2(y)),
        CFn::Sin => math!(sin, x.sin()),
        CFn::Cos => math!(cos, x.cos()),
        CFn::Tan => math!(tan, x.tan()),
        CFn::Exp => math!(exp, x.exp()),
        CFn::Ln => math!(log, x.ln()),
        CFn::Log2 => math!(log2, x.log2()),
        CFn::Log10 => math!(log10, x.log10()),
        CFn::Asin => math!(asin, x.asin()),
        CFn::Acos => math!(acos, x.acos()),
        CFn::Atan => math!(atan, x.atan()),
        CFn::Sinh => math!(sinh, x.sinh()),
        CFn::Cosh => math!(cosh, x.cosh()),
        CFn::Tanh => math!(tanh, x.tanh()),
        CFn::Asinh => math!(asinh, x.asinh()),
        CFn::Acosh => math!(acosh, x.acosh()),
        CFn::Exp2 => math!(exp2, x.exp2()),
        CFn::ExpM1 => math!(expm1, x.exp_m1()),
        CFn::Ln1p => math!(log1p, x.ln_1p()),
        CFn::Cbrt => math!(cbrt, x.cbrt()),
        CFn::Hypot => math!(hypot, x.hypot(y)),
        CFn::Fma => x.mul_add(y, f64::from_bits(*a.get(2)?)),
        _ => return None,
    }.to_bits())
}

/// Evaluate a binary operation, or say how it panics.
pub fn bin(op: BinOp, ty: Ty, a: u64, b: u64, trap: bool) -> Result<u64, &'static str> {
    if ty == Ty::F64 {
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        return Ok(match op {
            BinOp::Add => x + y, BinOp::Sub => x - y, BinOp::Mul => x * y, BinOp::Div => x / y, BinOp::Rem => x % y,
            _ => unreachable!("{op:?} of F64"),
        }.to_bits());
    }
    if ty == Ty::F32 {
        let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
        return Ok(match op {
            BinOp::Add => x + y, BinOp::Sub => x - y, BinOp::Mul => x * y, BinOp::Div => x / y, BinOp::Rem => x % y,
            _ => unreachable!("{op:?} of F32"),
        }.to_bits() as u64);
    }
    let (x, y) = (wide(ty, a), wide(ty, b));
    let (min, max) = limits(ty);
    let fit = |r: i128, msg| if trap && (r < min || r > max) { Err(msg) } else { Ok(mask(ty, r as u64)) };
    match op {
        BinOp::Add => fit(x + y, "attempt to add with overflow"),
        BinOp::Sub => fit(x - y, "attempt to subtract with overflow"),
        BinOp::Mul => match x.checked_mul(y) {
            Some(r) => fit(r, "attempt to multiply with overflow"),
            None if trap => Err("attempt to multiply with overflow"),
            None => Ok(mask(ty, a.wrapping_mul(b))),
        },
        BinOp::Div if y == 0 => Err("attempt to divide by zero"),
        BinOp::Rem if y == 0 => Err("attempt to calculate the remainder with a divisor of zero"),
        BinOp::Div if x / y > max => Err("attempt to divide with overflow"),
        BinOp::Rem if x / y > max => Err("attempt to calculate the remainder with overflow"),
        BinOp::Div => Ok(mask(ty, (x / y) as u64)),
        BinOp::Rem => Ok(mask(ty, (x % y) as u64)),
        BinOp::And => Ok(a & b),
        BinOp::Or => Ok(a | b),
        BinOp::Xor => Ok(a ^ b),
        BinOp::Shl | BinOp::Shr => {
            if trap && b >= ty.bits() as u64 {
                return Err(if op == BinOp::Shl { "attempt to shift left with overflow" } else { "attempt to shift right with overflow" });
            }
            let s = b & (ty.bits() as u64 - 1);
            Ok(mask(ty, if op == BinOp::Shl { a << s } else { (x >> s) as u64 }))
        }
    }
}

impl State {
    pub fn new(steps: u64) -> State { State { stdout: String::new(), stderr: String::new(), steps, mem: Memory::default(), depth: 0, strs: HashMap::new(), statics: HashMap::new(), tables: HashMap::new() } }

    /// Begin a call: addresses of its slots.
    pub fn enter(&mut self, slots: &[Slot]) -> Result<Vec<u64>, Stop> {
        if self.depth >= 200 { return Err(Stop::Limit); }
        self.depth += 1;
        slots.iter().map(|s| self.mem.alloc(s.size as usize).ok_or(Stop::Limit)).collect()
    }

    pub fn leave(&mut self, slots: Vec<u64>) {
        for s in slots { self.mem.end(s) }
        self.depth -= 1;
    }

    pub fn step(&mut self) -> Result<(), Stop> {
        if self.steps == 0 { return Err(Stop::Limit); }
        self.steps -= 1;
        Ok(())
    }

    /// `Inst::StrAddr`.
    pub fn str_addr(&mut self, sym: SymId, n: u32, text: &str) -> Result<u64, Stop> {
        // Another version of the function may have other strings.
        if let Some(&at) = self.strs.get(&(sym, n)) && self.mem.read(at, text.len() as u64) == Ok(text.as_bytes()) { return Ok(at) }
        let at = self.mem.constant(text.as_bytes()).ok_or(Stop::Limit)?;
        self.strs.insert((sym, n), at);
        Ok(at)
    }

    /// `Inst::TableAddr`.
    pub fn table_addr(&mut self, t: &Arc<Table>) -> Result<u64, Stop> {
        if let Some(&at) = self.tables.get(t) { return Ok(at) }
        let at = if !t.writable.is_empty() { self.mem.alloc(t.bytes.len()) } else { self.mem.constant(&t.bytes) }.ok_or(Stop::Limit)?;
        let mut bytes = t.bytes.clone();
        for &l in &t.links {
            let word = &mut bytes[l as usize..][..8];
            let offset = u64::from_le_bytes((&*word).try_into().unwrap());
            word.copy_from_slice(&(at + offset).to_le_bytes());
        }
        for &(l, sym, _) in &t.writable {
            let word = &mut bytes[l as usize..][..8];
            let canonical = self.statics.entry(sym).or_insert(u64::from_le_bytes((&*word).try_into().unwrap()));
            word.copy_from_slice(&canonical.to_le_bytes());
        }
        for &(l, f) in &t.funcs { bytes[l as usize..][..8].copy_from_slice(&fn_addr(f).to_le_bytes()) }
        if !t.writable.is_empty() { self.mem.write(at, &bytes).map_err(Stop::Broken)? } else { self.mem.fill_constant(at, &bytes) }
        self.tables.insert(t.clone(), at);
        Ok(at)
    }

    /// `Inst::Format` and `Inst::FormatFixed`.
    pub fn format(&mut self, text: &str, buf: u64) -> Result<u64, Stop> {
        self.mem.write(buf, text.as_bytes()).map_err(Stop::Broken)?;
        Ok(text.len() as u64)
    }

    /// `Inst::PanicBytes`.
    pub fn panic_bytes(&self, at: u64, len: u64, loc: Loc) -> Stop {
        match self.mem.read(at, len) { Ok(b) => Stop::Panic(String::from_utf8_lossy(b).into(), loc), Err(e) => Stop::Broken(e) }
    }

    pub fn print_bytes(&mut self, at: u64, len: u64) -> Result<(), Stop> {
        let b = self.mem.read(at, len).map_err(Stop::Broken)?;
        self.stdout.push_str(&String::from_utf8_lossy(b));
        Ok(())
    }

    /// The interpreters run one thread. A strong exchange may implement a weak one.
    pub fn atomic(&mut self, op: tovi_ir::AtomicOp, ty: Ty, a: &[u64]) -> Result<u64, Stop> {
        use tovi_ir::AtomicOp::*;
        if op.inputs() == 0 { return Ok(0) }
        if op == Store { self.mem.store(ty, a[0], a[1]).map_err(Stop::Broken)?; return Ok(0) }
        let old = self.mem.load_any(ty, a[0]).map_err(Stop::Broken)?.ok_or_else(|| Stop::Broken("uninitialized atomic".into()))?;
        let x = a[1];
        let new = match op {
            Load => return Ok(old),
            Swap => x,
            CompareExchange if old != x => return Ok(old),
            CompareExchange => a[2],
            Add => old.wrapping_add(x), Sub => old.wrapping_sub(x),
            And => old & x, Nand => !(old & x), Or => old | x, Xor => old ^ x,
            Min | Max => if (wide(ty, old) < wide(ty, x)) == (op == Min) { old } else { x },
            _ => unreachable!(),
        };
        self.mem.store(ty, a[0], new).map_err(Stop::Broken)?;
        Ok(old)
    }
    /// `Inst::CallC`.
    pub fn c(&mut self, f: CFn, a: &[u64]) -> Result<u64, Stop> {
        let broken = |e| Stop::Broken(format!("{f:?}: {e}"));
        match f {
            // The interpreter runs as a program called "tovi" with no arguments,
            // an empty environment and an empty input stream.
            CFn::Argv => {
                let name = self.mem.constant(b"tovi\0").ok_or(Stop::Limit)?;
                let mut table = [0; 16];
                table[..8].copy_from_slice(&name.to_le_bytes());
                let argv = self.mem.constant(&table).ok_or(Stop::Limit)?;
                return self.mem.constant(&argv.to_le_bytes()).ok_or(Stop::Limit);
            }
            CFn::Fwrite => { self.print_bytes(a[0], a[1] * a[2])?; return Ok(a[2]) }
            CFn::Signal | CFn::Strerror => return Ok(0),
            CFn::Stdout => {
                // The interpreter prints immediately. Equal current and base
                // pointers in the FILE struct (Darwin + Linux glibc) indicate no pending bytes.
                let file = self.mem.constant(&[0; 64]).ok_or(Stop::Limit)?;
                return self.mem.constant(&file.to_le_bytes()).ok_or(Stop::Limit);
            }
            CFn::PosixGetline => return Ok(u64::MAX), // Its -1: the end.
            CFn::Errno | CFn::Stdin => return self.mem.constant(&[0; 8]).ok_or(Stop::Limit),
            CFn::Getenv | CFn::GetLine | CFn::Fsync | CFn::Readlink | CFn::Syscall
            | CFn::PosixSpawn | CFn::Fork | CFn::Dup2 | CFn::Execve | CFn::RawExit
            | CFn::ActionsCwdPtr | CFn::Pipe2 | CFn::Flush | CFn::Ferror | CFn::Isatty => return Ok(0),
            CFn::Malloc => return self.mem.malloc(a[0]).ok_or(Stop::Limit),
            CFn::Calloc => {
                let n = a[0].checked_mul(a[1]).ok_or(Stop::Limit)?;
                let at = self.mem.malloc(n).ok_or(Stop::Limit)?;
                self.mem.write(at, &vec![0; n as usize]).map_err(broken)?;
                return Ok(at);
            }
            CFn::Write if a[0] == 1 => { self.print_bytes(a[1], a[2])?; return Ok(a[2]); }
            CFn::Write => {
                let b = self.mem.read(a[1], a[2]).map_err(broken)?;
                self.stderr.push_str(&String::from_utf8_lossy(b));
                return Ok(a[2]);
            }
            CFn::Abort => return Err(Stop::Exit(134)),
            CFn::Exit => return Err(Stop::Exit(a[0] as i32)),
            CFn::Realloc => return self.mem.realloc(a[0], a[1]).map_err(broken)?.ok_or(Stop::Limit),
            CFn::Free => self.mem.free(a[0]),
            CFn::Memcpy => self.mem.copy_apart(a[0], a[1], a[2], 1),
            CFn::Memmove => self.mem.copy(a[0], a[1], a[2]),
            CFn::Memset if a[2] > mem::LIMIT as u64 => Err("too long".into()),
            CFn::Memset => self.mem.write(a[0], &vec![a[1] as u8; a[2] as usize]),
            CFn::Memcmp => {
                let o = self.mem.read(a[0], a[2]).map_err(broken)?.cmp(self.mem.read(a[1], a[2]).map_err(broken)?);
                return Ok(mask(Ty::I32, o as i8 as u64));
            }
            CFn::Strtod => {
                let mut text = String::new();
                loop {
                    match self.mem.read(a[0] + text.len() as u64, 1).map_err(broken)?[0] { 0 => break, b => text.push(b as char) }
                }
                return text.parse::<f64>().map(f64::to_bits).map_err(|e| broken(e.to_string()));
            }
            CFn::Strtof => {
                let mut text = String::new();
                loop {
                    match self.mem.read(a[0] + text.len() as u64, 1).map_err(broken)?[0] { 0 => break, b => text.push(b as char) }
                }
                return text.parse::<f32>().map(|x| x.to_bits() as u64).map_err(|e| broken(e.to_string()));
            }
            _ => return pure(f, a).ok_or_else(|| Stop::Broken(format!("{f:?} without arguments"))),
        }.map_err(broken)?;
        Ok(0)
    }
}

/// What is known of a value where bytes that were never written may go in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Is {
    Set,
    /// A Bool that is 0 or 1, and nobody knows which: the result of a comparison.
    Flag,
    /// A Bool with the lowest bit set and unknown ones above, from `true | x`: it holds as a condition, but it is not the number 1.
    True,
    /// Any bits at all, also in a Bool, whose byte may be a part of another variant.
    Unset,
}
impl Is {
    /// Of `a op b` for two Bools of which one is not set, with the values of those that are.
    fn of_both(op: BinOp, a: (Is, u64), b: (Is, u64)) -> Is {
        let either = |x: (Is, u64)| a == x || b == x;
        let has = |x: Is| a.0 == x || b.0 == x;
        let small = |x: Is| matches!(x, Is::Set | Is::Flag);
        match op {
            BinOp::And if either((Is::Set, 0)) => Is::Set,
            BinOp::And if has(Is::True) && either((Is::Set, 1)) => Is::Set,
            BinOp::And if small(a.0) || small(b.0) => Is::Flag,
            BinOp::And if a.0 == Is::True && b.0 == Is::True => Is::True,
            BinOp::Or if either((Is::Set, 1)) => if small(a.0) && small(b.0) { Is::Set } else { Is::True },
            BinOp::Or if has(Is::True) => Is::True,
            BinOp::Or | BinOp::Xor if small(a.0) && small(b.0) => Is::Flag,
            _ => Is::Unset,
        }
    }
}

impl<'a> Interp<'a> {
    pub fn new(funcs: &'a HashMap<SymId, Func>, steps: u64) -> Self { Interp { funcs, state: State::new(steps), claims: None } }

    pub fn call(&mut self, sym: SymId, args: &[u64]) -> Result<u64, Stop> {
        let f = self.funcs.get(&sym).ok_or_else(|| Stop::Broken(format!("no body for {sym:?}")))?;
        let slots = self.state.enter(&f.slots)?;
        let r = self.run(f, args, &slots);
        self.state.leave(slots);
        r
    }

    /// An operation that makes or reads a vector: the two halves of 8 bytes, and a bit for each number in it that was never
    /// written. None if there is no vector in it. `gone`: those bits of the operands.
    fn vector(&mut self, f: &Func, node: &Node, val: &[u64], high: &[u64], gone: &dyn Fn(Value) -> u8) -> Result<Option<(u64, u64, u8)>, String> {
        let split = |v: Value| -> Vec<Option<u64>> {
            let (lo, hi, ty) = (val[v.0 as usize], high[v.0 as usize], f.ty(v));
            let l = match ty {
                Ty::F64x2 => vec![lo, hi],
                Ty::F32x4 => vec![lo as u32 as u64, lo >> 32, hi as u32 as u64, hi >> 32],
                Ty::F32x2 => vec![lo as u32 as u64, lo >> 32],
                _ => vec![lo],
            };
            l.into_iter().enumerate().map(|(i, x)| (gone(v) >> i & 1 == 0).then_some(x)).collect()
        };
        let (ty, lane) = (node.ty, node.ty.lane());
        let l: Vec<Option<u64>> = match node.op {
            Op::Store { addr, off, a } if f.ty(a).is_vector() => {
                let lane = f.ty(a).lane();
                for (i, x) in split(a).into_iter().enumerate() {
                    let at = val[addr.0 as usize].wrapping_add_signed(off as i64).wrapping_add(i as u64 * lane.size() as u64);
                    match x { Some(x) => self.state.mem.store(lane, at, x), None => self.state.mem.store_undefined(lane, at) }?;
                }
                return Ok(Some((0, 0, 0)))
            }
            Op::Half { a, high } => { let l = split(a); l[if high { l.len() / 2..l.len() } else { 0..l.len() / 2 }].to_vec() }
            _ if !ty.is_vector() => return Ok(None),
            Op::Join { a, b } => [split(a), split(b)].concat(),
            Op::Bin { op, a, b, .. } => split(a).into_iter().zip(split(b)).map(|(a, b)| match (a, b) { (Some(a), Some(b)) => bin(op, lane, a, b, false).map(Some).map_err(str::to_string), _ => Ok(None) }).collect::<Result<_, _>>()?,
            Op::Neg { a, .. } => split(a).into_iter().map(|a| Some(a? ^ 1 << (lane.bits() - 1))).collect(),
            Op::Float { op, a } => split(a).into_iter().map(|a| Some(float(op, lane, a?))).collect(),
            Op::Load { addr, off } => {
                let at = val[addr.0 as usize].wrapping_add_signed(off as i64);
                (0..ty.size() / lane.size()).map(|i| self.state.mem.load_any(lane, at.wrapping_add((i * lane.size()) as u64))).collect::<Result<_, _>>()?
            }
            _ => return Err(format!("{node:?} cannot work on vectors")),
        };
        let gone = l.iter().enumerate().fold(0, |m, (i, x)| m | (x.is_none() as u8) << i);
        let x = |i: usize| l.get(i).copied().flatten().unwrap_or(0);
        let (lo, hi) = if lane.size() == 4 { (x(0) | x(1) << 32, x(2) | x(3) << 32) } else { (x(0), x(1)) };
        Ok(Some((lo, hi, gone)))
    }

    fn run(&mut self, f: &Func, args: &[u64], slots: &[u64]) -> Result<u64, Stop> {
        let mut val = vec![0u64; f.nodes.len()];
        // Values read from bytes that were never written. The optimizer may
        // move them (Load, Store, block parameters) and calculate with them, but no effect, address
        // or decision may depend on them.
        let mut is = vec![Is::Set; f.nodes.len()];
        // The upper 8 bytes of vectors, and which of their numbers are unset.
        let mut high = vec![0u64; if f.nodes.iter().any(|n| n.ty.is_vector()) { f.nodes.len() } else { 0 }];
        let mut gone = vec![0u8; high.len()];
        let claims = self.claims.and_then(|c| c.get(&f.sym));
        let check = |v: Value, bits: u64| {
            let (Some(c), ty) = (claims, f.ty(v)) else { return Ok(()) };
            let ((lo, hi), x) = (c[v.0 as usize], wide(ty, bits));
            if ty.is_float() || (lo..=hi).contains(&x) { return Ok(()) }
            Err(Stop::Broken(format!("{v:?} = {:?} is {x}, which is not in {lo}..={hi}", f.node(v).op)))
        };
        let (mut b, mut incoming) = (0usize, args.iter().map(|&a| (a, Is::Set, 0, 0)).collect::<Vec<_>>());
        loop {
            let bl = &f.blocks[b];
            for (p, a) in bl.params.iter().zip(&incoming) {
                (val[p.0 as usize], is[p.0 as usize]) = (a.0, a.1);
                if !high.is_empty() { (high[p.0 as usize], gone[p.0 as usize]) = (a.2, a.3) }
                if a.1 == Is::Set { check(*p, a.0)? }
            }
            for &v in &bl.nodes {
                self.state.step()?;
                let node = f.node(v);
                let g = |x: Value| val[x.0 as usize];
                is[v.0 as usize] = Is::Set;
                let state = |x: Value| is[x.0 as usize];
                let unset = |x: Value| state(x) != Is::Set;
                let first = |l: &[Value]| l.iter().copied().find(|&x| unset(x));
                let mut any = None;
                node.op.operands(&f.pool, |x| if unset(x) { any = Some(x) });
                // What the processor does all the same, whoever needs the result: it divides, reads, writes and calls. An operand that
                // decides whether that goes well has to be set. Another one only makes the result unset, after everything has been
                // done. A new operation has to be put on one side here.
                let decides = match node.op {
                    Op::DivUnchecked { a, b } | Op::RemUnchecked { a, b } => first(&[b]).or(any.filter(|_| g(b) == 0 || node.ty.is_signed() && g(b) == mask(node.ty, !0)).map(|_| a)),
                    Op::Load { addr, .. } | Op::Store { addr, .. } => first(&[addr]),
                    Op::Vector { store: true, .. } => any,
                    Op::Vector { e, a, b, c, .. } => first(&[a]).or(first(&[b]).filter(|_| e.0.contains(&Lane::B))).or(first(&[c]).filter(|_| e.0.contains(&Lane::C))),
                    Op::Packet { kind: Packet::Copy, .. } => any,
                    Op::Packet { kind: Packet::Fill | Packet::Sum | Packet::Count(_) | Packet::Min | Packet::Max, a, .. } => first(&[a]),
                    Op::Call { .. } | Op::CallAt { .. } | Op::CallC { .. } | Op::Atomic { .. } | Op::Copy { .. } | Op::Bounds { .. } | Op::PrintStr(_) | Op::PrintVal(_)
                    | Op::PrintFixed { .. } | Op::PrintBytes { .. } | Op::Format { .. } | Op::FormatFixed { .. } | Op::PanicBytes { .. } => any,
                    // These may panic.
                    Op::Bin { .. } | Op::Neg { .. } => any.filter(|_| node.op.has_effect(node.ty)),
                    Op::Param | Op::Const(_) | Op::Cmp { .. } | Op::Not(_) | Op::Cast(_) | Op::Bits(_) | Op::Select { .. } | Op::MulHi { .. } | Op::Float { .. } | Op::Fma { .. }
                    | Op::Join { .. } | Op::Half { .. } | Op::Bit { .. } | Op::Rotate { .. } | Op::FnAddr(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) => None,
                };
                if let Some(x) = decides { return Err(Stop::Broken(format!("{v:?} uses {x:?}, which was read from memory never written"))) }
                // The side that is not chosen does not matter, and of two conditions one may be enough.
                let mut left = Is::Unset;
                match node.op {
                    Op::Select { cond, a, b } if matches!(state(cond), Is::Set | Is::True) => {
                        let x = if g(cond) != 0 { a } else { b };
                        (any, left) = (first(&[x]), state(x));
                    }
                    Op::Bin { op, a, b, .. } if any.is_some() && node.ty == Ty::Bool => {
                        left = Is::of_both(op, (state(a), g(a)), (state(b), g(b)));
                        if left == Is::Set { any = None }
                    }
                    Op::Cmp { .. } => left = Is::Flag,
                    Op::Not(a) if node.ty == Ty::Bool && state(a) == Is::Flag => left = Is::Flag,
                    _ => {}
                }
                let spoiled = any.is_some();
                if !high.is_empty() {
                    // A number that is no vector is unset as a whole.
                    let of = |x: Value| if f.ty(x).is_vector() { gone[x.0 as usize] } else { unset(x) as u8 };
                    if let Some((lo, hi, no)) = self.vector(f, node, &val, &high, &of).map_err(Stop::Broken)? {
                        (val[v.0 as usize], high[v.0 as usize], gone[v.0 as usize]) = (lo, hi, no);
                        if no != 0 { is[v.0 as usize] = Is::Unset }
                        continue
                    }
                }
                // Memory is unset where an unset number is written. What reads memory goes on below.
                let mut write = |lane: Ty, at: u64, size: u32| {
                    (0..size).step_by(lane.size().max(1) as usize).try_for_each(|i| self.state.mem.store_undefined(lane, at.wrapping_add(i as u64))).map_err(Stop::Broken)
                };
                match node.op {
                    _ if !spoiled => {}
                    Op::Store { addr, off, a } => { write(f.ty(a).lane(), g(addr).wrapping_add_signed(off as i64), f.ty(a).size())?; continue }
                    Op::Packet { kind: Packet::Fill, lane, a, .. } => { write(lane, g(a), 16)?; continue }
                    Op::Vector { .. } | Op::Packet { .. } => {}
                    // A condition that holds is one, whatever else is in its byte.
                    _ => { val[v.0 as usize] = (left == Is::True) as u64; is[v.0 as usize] = left; continue }
                }
                let r = match node.op {
                    Op::Param => return Err(Stop::Broken("parameter in a body".into())),
                    Op::Const(c) => c,
                    Op::Bin { op, a, b, trap, loc } => bin(op, node.ty, g(a), g(b), trap).map_err(|m| Stop::Panic(m.into(), loc))?,
                    Op::DivUnchecked { a, b } => bin(BinOp::Div, node.ty, g(a), g(b), true).map_err(|m| Stop::Broken(m.into()))?,
                    Op::RemUnchecked { a, b } => bin(BinOp::Rem, node.ty, g(a), g(b), true).map_err(|m| Stop::Broken(m.into()))?,
                    Op::Cmp { op, a, b } => {
                        cmp(op, f.ty(a), g(a), g(b)) as u64
                    }
                    Op::Not(a) => mask(node.ty, !g(a)),
                    Op::Neg { a, .. } if node.ty == Ty::F64 => g(a) ^ 1 << 63,
                    Op::Neg { a, .. } if node.ty == Ty::F32 => g(a) ^ 1 << 31,
                    Op::Neg { a, trap, loc } => {
                        if trap && g(a) == 1 << (node.ty.bits() - 1) { return Err(Stop::Panic("attempt to negate with overflow".into(), loc)); }
                        mask(node.ty, g(a).wrapping_neg())
                    }
                    Op::Cast(a) if (f.ty(a), node.ty) == (Ty::Usize, Ty::Usize) => promised(g(a)),
                    Op::Cast(a) => cast(f.ty(a), node.ty, g(a)),
                    Op::Bits(a) => g(a),
                    Op::Float { op, a } => float(op, node.ty, g(a)),
                    Op::Fma { a, b, c } => fma(node.ty, g(a), g(b), g(c)),
                    Op::Join { .. } | Op::Half { .. } => return Err(Stop::Broken("a vector where none is".into())),
                    Op::Bit { op, a } => bit(op, f.ty(a), g(a)),
                    Op::Rotate { left, a, b } => rotate(left, node.ty, g(a), g(b)),
                    Op::Select { cond, a, b } => if g(cond) != 0 { g(a) } else { g(b) },
                    Op::MulHi { a, b } => mul_hi(node.ty, g(a), g(b)),
                    Op::Call { callee, args, caller } => {
                        let a: Vec<u64> = f.args(args).iter().map(|&x| g(x)).collect();
                        self.call(callee, &a).map_err(|s| s.seen_from(caller))?
                    }
                    Op::FnAddr(sym) => fn_addr(sym),
                    Op::CallAt { args } => {
                        let mut a: Vec<u64> = f.args(args).iter().map(|&x| g(x)).collect();
                        let to = called(a.pop())?;
                        self.call(to, &a)?
                    }
                    Op::Atomic { op, ty, args } => self.state.atomic(op, ty, &f.args(args).iter().map(|&x| g(x)).collect::<Vec<_>>())?,
                    Op::CallC { f: c, args } => {
                        let a: Vec<u64> = f.args(args).iter().map(|&x| g(x)).collect();
                        self.state.c(c, &a)?
                    }
                    Op::SlotAddr(s) => slots[s.0 as usize],
                    Op::StrAddr(s) => self.state.str_addr(f.sym, s, &f.strs[s as usize])?,
                    Op::TableAddr(n) => self.state.table_addr(&f.tables[n as usize])?,
                    Op::Load { addr, off } => {
                        let r = self.state.mem.load_any(node.ty, g(addr).wrapping_add_signed(off as i64)).map_err(Stop::Broken)?;
                        if r.is_none() { is[v.0 as usize] = Is::Unset }
                        r.unwrap_or(0)
                    }
                    Op::Store { addr, off, a } => { self.state.mem.store(f.ty(a), g(addr).wrapping_add_signed(off as i64), g(a)).map_err(Stop::Broken)?; 0 }
                    Op::Vector { bytes, e, store, lane, a, b, c } => {
                        use Lane::*;
                        let size = lane.size() as u64;
                        let mut sum = 0u64;
                        let width = u64::from(bytes.min(16)) / size;
                        for packet in 0..u64::from(bytes).div_ceil(16) {
                            let mut values = [0; 16];
                            for i in 0..width {
                                let n = packet * width + i;
                                let load = |v, j: u64| self.state.mem.load(lane, g(v).wrapping_add(j * size)).map_err(Stop::Broken);
                                let mut stack = [0; 4];
                                let mut top = 0;
                                for token in e.0 {
                                    let x = match token {
                                        End => break,
                                        A => load(a, n)?, Next => load(a, n + 1)?, Skip => load(a, n + 2)?,
                                        B => load(b, n)?, C => load(c, n)?,
                                        ScalarB => g(b), ScalarC => g(c),
                                        Index => g(c).wrapping_add(n),
                                        _ => {
                                            top -= 2;
                                            bin(token.binary().unwrap(), lane, stack[top], stack[top + 1], false).map_err(|e| Stop::Broken(e.into()))?
                                        }
                                    };
                                    stack[top] = x;
                                    top += 1;
                                }
                                values[i as usize] = stack[0];
                            }
                            for i in 0..width {
                                let value = values[i as usize];
                                if store {
                                    self.state.mem.store(lane, g(a).wrapping_add(packet * 16 + i * size), value).map_err(Stop::Broken)?;
                                } else { sum = mask(lane, sum.wrapping_add(value)); }
                            }
                        }
                        sum
                    }
                    Op::Packet { kind, lane, a, b } => {
                        let mut lanes = [None; 16];
                        let mut r = 0u64;
                        let size = lane.size() as u64;
                        for (i, x) in lanes[..16 / size as usize].iter_mut().enumerate() {
                            let load = |v| self.state.mem.load(lane, g(v).wrapping_add(i as u64 * size)).map_err(Stop::Broken);
                            match kind {
                                Packet::Sum => r = mask(node.ty, r.wrapping_add(cast(lane, node.ty, load(a)?))),
                                Packet::Count(op) => r += cmp(op, lane, load(a)?, g(b.unwrap())) as u64,
                                Packet::Min | Packet::Max => {
                                    let y = load(a)?;
                                    if i == 0 || cmp(CmpOp::Lt, lane, y, r) == (kind == Packet::Min) { r = y }
                                }
                                Packet::Fill => *x = Some(g(b.unwrap())),
                                Packet::Copy => *x = self.state.mem.load_any(lane, g(b.unwrap()).wrapping_add(i as u64 * size)).map_err(Stop::Broken)?,
                            }
                        }
                        if kind.stores() {
                            for (i, x) in lanes[..16 / size as usize].iter().enumerate() {
                                let at = g(a).wrapping_add(i as u64 * size);
                                match *x {
                                    Some(y) => self.state.mem.store(lane, at, y),
                                    None => self.state.mem.store_undefined(lane, at),
                                }.map_err(Stop::Broken)?;
                            }
                        }
                        r
                    }
                    Op::Copy { to, from, size, align } => { self.state.mem.copy_apart(g(to), g(from), size as u64, align).map_err(Stop::Broken)?; 0 }
                    Op::Bounds { index, len, loc } => {
                        let (i, n) = (g(index), g(len));
                        if i >= n { return Err(Stop::Panic(format!("index out of bounds: the len is {n} but the index is {i}"), loc)) }
                        0
                    }
                    Op::PrintFixed { a, digits } => { self.state.stdout.push_str(&format!("{:.*}", digits as usize, f64::from_bits(g(a)))); 0 }
                    Op::PrintBytes { addr, len } => { self.state.print_bytes(g(addr), g(len))?; 0 }
                    Op::Format { a, debug, buf } => self.state.format(&if debug { debug_text(f.ty(a), g(a)) } else { text(f.ty(a), g(a)) }, g(buf))?,
                    Op::FormatFixed { a, digits, buf } => self.state.format(&format!("{:.*}", digits as usize, f64::from_bits(g(a))), g(buf))?,
                    Op::PanicBytes { addr, len, loc } => return Err(self.state.panic_bytes(g(addr), g(len), loc)),
                    Op::PrintStr(s) => { self.state.stdout.push_str(&f.strs[s as usize]); 0 }
                    Op::PrintVal(a) => { self.state.stdout.push_str(&text(f.ty(a), g(a))); 0 }
                };
                val[v.0 as usize] = r;
                if spoiled { is[v.0 as usize] = Is::Unset }
                if is[v.0 as usize] == Is::Set { check(v, r)? }
            }
            self.state.step()?;
            if let Term::Branch { cond: v, .. } | Term::Return(Some(v)) = &bl.term && is[v.0 as usize] != Is::Set && (is[v.0 as usize] != Is::True || matches!(bl.term, Term::Return(_))) {
                return Err(Stop::Broken(format!("{v:?} was read from memory never written")));
            }
            let e = match &bl.term {
                Term::Jump(e) => e,
                Term::Branch { cond, then, els } => if val[cond.0 as usize] != 0 { then } else { els },
                Term::Return(v) => return Ok(v.map_or(0, |v| val[v.0 as usize])),
                Term::Panic { msg, loc } => return Err(Stop::Panic(f.strs[*msg as usize].clone(), *loc)),
                Term::Unreachable => return Err(Stop::Broken("reached Unreachable".into())),
            };
            let of = |v: Value| (val[v.0 as usize], is[v.0 as usize], high.get(v.0 as usize).copied().unwrap_or(0), gone.get(v.0 as usize).copied().unwrap_or(0));
            incoming = e.args.iter().map(|&v| of(v)).collect();
            b = e.to.0 as usize;
        }
    }
}
