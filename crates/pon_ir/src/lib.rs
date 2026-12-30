//! The contract shared by every Pon crate. See docs/DESIGN.md.
//! Data only: no crate-specific logic belongs here.
use std::sync::Arc;

pub mod table;

/// Per compilation. Workers inherit the requesting engine's policy and
/// suspended test jobs restore theirs before linking another test.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Cleanup {
    #[default]
    Off,
    Observable { release: bool },
    All { release: bool },
    /// The same where there can be more than one thread, or panics that do not end the program.
    Threads { release: bool },
}
thread_local! {
    static CLEANUP: std::cell::Cell<Cleanup> = const { std::cell::Cell::new(Cleanup::Off) };
}
impl Cleanup {
    pub fn select(self) { CLEANUP.set(self) }
    pub fn current() -> Self { CLEANUP.get() }
}
#[inline]
pub fn cleanup() -> bool { CLEANUP.get() != Cleanup::Off }
/// Can there be more than one thread, or panics that do not end the program?
#[inline]
pub fn threads() -> bool { matches!(CLEANUP.get(), Cleanup::Threads { .. }) }
/// The length of a text that `PanicBytes` gets has this bit too if the text lasts as long as the program. Who catches
/// the panic gets a `&str` then, and a `String` otherwise. Within the message of another panic only such a text is
/// shown. Only if there is `cleanup`.
pub const LASTS: u64 = 1 << 63;
/// The order of a `CompilerFence` that says that this thread is waiting for another one: `std::hint::spin_loop`.
pub const SPIN: u64 = 5;
pub fn checked_cleanup() -> bool {
    matches!(CLEANUP.get(), Cleanup::Observable { release: false } | Cleanup::All { release: false } | Cleanup::Threads { release: false })
}

/// Address, values, order, then failure order for CompareExchange. Fences
/// take only an order. Orders are U8: relaxed, acquire, release, both, seq-cst.
/// Even unused loads and failed exchanges are observable.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AtomicOp { Load, Store, Swap, CompareExchange, Add, Sub, And, Nand, Or, Xor, Min, Max, Fence, CompilerFence }
impl AtomicOp {
    pub fn ret(self, ty: Ty) -> Ty { if matches!(self, Self::Store | Self::Fence | Self::CompilerFence) { Ty::Unit } else { ty } }
    pub fn inputs(self) -> usize {
        match self { Self::Fence | Self::CompilerFence => 0, Self::Load => 1, Self::CompareExchange => 3, _ => 2 }
    }
    pub fn valid(self, ty: Ty, args: &[Ty]) -> bool {
        let n = self.inputs();
        if n == 0 { return ty == Ty::Unit && args == [Ty::U8] }
        ty.is_int() && args.len() == n + 1 + (self == Self::CompareExchange) as usize &&
            args[0] == Ty::Usize && args[1..n].iter().all(|&v| v == ty) && args[n..].iter().all(|&v| v == Ty::U8)
    }
}

/// Stable for the life of a process. Assigned by `pon_front::Sigs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct SymId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Unit, Bool, I32, U32, I64, U64, Usize, I8, U8, I16, U16, F32, F64,
    /// Several numbers side by side in one register. Only the optimizer makes them: they are in no `IrFn`.
    F32x2, F32x4, F64x2,
}
// Addresses are Usize values. Language types that need no code of their own are
// expressed with these: isize is I64, char is U32, structs are memory or scalars.

impl Ty {
    /// Kept in the registers for floating-point numbers.
    pub fn is_float(self) -> bool { matches!(self, Ty::F32 | Ty::F64) || self.is_vector() }
    pub fn is_vector(self) -> bool { matches!(self, Ty::F32x2 | Ty::F32x4 | Ty::F64x2) }
    /// The type of each number of a vector, or the type itself.
    pub fn lane(self) -> Ty { match self { Ty::F32x2 | Ty::F32x4 => Ty::F32, Ty::F64x2 => Ty::F64, t => t } }
    /// Two of this type side by side.
    pub fn twice(self) -> Option<Ty> { Some(match self { Ty::F32 => Ty::F32x2, Ty::F32x2 => Ty::F32x4, Ty::F64 => Ty::F64x2, _ => return None }) }
    pub fn is_int(self) -> bool { !matches!(self, Ty::Unit | Ty::Bool) && !self.is_float() }
    /// Signed integers; not floating-point numbers.
    pub fn is_signed(self) -> bool { matches!(self, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64) }
    /// Bytes in memory, which is also the alignment, but for vectors: those are aligned as their numbers. Bool is one byte, 0 or 1.
    pub fn size(self) -> u32 { self.bits().div_ceil(8) }
    /// Width of the value in bits. Bool is 1, Unit is 0.
    pub fn bits(self) -> u32 {
        match self {
            Ty::Unit => 0, Ty::Bool => 1, Ty::I8 | Ty::U8 => 8, Ty::I16 | Ty::U16 => 16,
            Ty::I32 | Ty::U32 | Ty::F32 => 32, Ty::I64 | Ty::U64 | Ty::Usize | Ty::F64 | Ty::F32x2 => 64, Ty::F32x4 | Ty::F64x2 => 128,
        }
    }
}

// ---------------------------------------------------------------- IR

/// Index into `IrFn::insts`. A value may be used any number of times, but only
/// by later instructions, or the terminator, of the SAME block.
/// Data crosses blocks through locals.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Value(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Local(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockId(pub u32);

/// Position relative to the function: `line` counts from the line of the `fn`
/// keyword (which is 0), so moving a function never invalidates its code.
/// `col` is 1-based and counts characters, as rustc does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Pos { pub line: u32, pub col: u32 }
impl Pos {
    /// The caller of the current function supplies this position.
    pub const CALLER: Self = Self { line: 0, col: u32::MAX };
    /// No user source position for an untracked library panic.
    pub const LIBRARY: Self = Self { line: 1, col: 0 };
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BinOp { Add, Sub, Mul, Div, Rem, And, Or, Xor, Shl, Shr }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CmpOp { Eq, Ne, Lt, Le, Gt, Ge }
/// As the f64 methods of the same name. `Round` rounds halves away from zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FloatOp { Sqrt, Abs, Floor, Ceil, Trunc, Round }
/// Bit operations on integers. `LeadingZeros`, `TrailingZeros` and `CountOnes`
/// produce `U32`; `SwapBytes` and `ReverseBits` produce `ty`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BitOp { LeadingZeros, TrailingZeros, CountOnes, SwapBytes, ReverseBits }

/// Parameter `param` is the address of a place of `size` bytes that lasts for the
/// whole call. `unique` (from `&mut T`): during the call the place is read and written only
/// through this parameter or addresses made from it. Otherwise (from `&T`): nobody
/// writes it during the call. The place is readable throughout the call, with `unique` also
/// writable, and was written before it, except for bytes nobody reads. This is about the place itself, not about memory that
/// addresses stored in it lead to. `out` (with `unique`): the function has a result to write
/// there. What is there before the call matters to nobody, and neither does what is there
/// after it in bytes that are no part of the result, such as those of another variant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Promise { pub param: u32, pub size: u32, pub unique: bool, pub out: bool }

/// Index into `IrFn::slots`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SlotId(pub u32);
/// Memory in the frame of a function. Every call has its own; the contents
/// start out undefined, and nothing uses the address after the call returns.
/// `align` is 1, 2, 4, 8 or 16. `size` may be large: a frame of more than one
/// page (16 KB) must touch every page in order from the top, so that running out of stack is
/// always a fault and never a write into other memory.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Slot { pub size: u32, pub align: u32 }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Inst {
    /// `bits` holds the value (`f64::to_bits` for F64); bits above the type's width are zero.
    Const { ty: Ty, bits: u64 },
    /// Bool: does this build check for overflow? True, except that the optimizer makes it
    /// false where it also ignores the `trap` of Bin and Neg. For checks that no other
    /// instruction makes.
    Checked,
    Get(Local),
    /// Defines no usable value.
    Set(Local, Value),
    /// Operands and result have type `ty`, except that the right operand of
    /// Shl/Shr is always U64 (the front end sign- or zero-extends it).
    /// `trap: true`: panic as rustc debug builds do, on overflow or a shift
    /// amount >= the bit width. `trap: false`: wrap (shift amounts are masked).
    /// Div/Rem ALWAYS panic on a zero divisor and on MIN / -1.
    /// And/Or/Xor also accept Bool.
    /// F64 has Add, Sub, Mul, Div and Rem (C's `fmod`), IEEE with rounding to
    /// nearest. They never panic and `trap` is false. Each operation rounds:
    /// never fuse a multiplication and an addition.
    Bin { op: BinOp, ty: Ty, a: Value, b: Value, trap: bool, pos: Pos },
    /// Result is Bool. `ty` is the operand type, not Unit. With a NaN only Ne
    /// is true, so for F64 `!(a < b)` is not `a >= b`.
    Cmp { op: CmpOp, ty: Ty, a: Value, b: Value },
    /// Bitwise not for integers, logical not for Bool.
    Not { ty: Ty, a: Value },
    /// Signed integers, which panic on MIN when `trap`, and F64 (flips the sign bit).
    Neg { ty: Ty, a: Value, trap: bool, pos: Pos },
    /// Rust `as`: truncate, or extend by the SOURCE type's signedness. Bool to int is 0/1.
    /// From F64: round toward zero, saturate at the limits of `to`, NaN gives 0.
    /// To F64: round to nearest even. Never between Bool and F64.
    /// From Usize to Usize it changes nothing, and says that this is an address or a length: less than 2^63.
    Cast { from: Ty, to: Ty, a: Value },
    Float { op: FloatOp, ty: Ty, a: Value },
    /// Fused multiply-add: `a * b + c` with a single rounding (`F32` or `F64`).
    Fma { ty: Ty, a: Value, b: Value, c: Value },
    /// Unary integer bit operation. `LeadingZeros`, `TrailingZeros` and `CountOnes`
    /// return `U32`; `SwapBytes` and `ReverseBits` return `ty`.
    Bit { op: BitOp, ty: Ty, a: Value },
    /// Wrapping bit rotation of `a` (any integer `ty`) by `b` (`U32`), returning `ty`.
    Rotate { left: bool, ty: Ty, a: Value, b: Value },
    /// Upper half of the double-width product of `a` and `b` (signed or unsigned by `ty`; 32 or 64 bits).
    MulHi { ty: Ty, a: Value, b: Value },
    /// At most 8 arguments that are not F64, and at most 8 F64, in any order.
    /// Boxed arguments keep instructions at 32 bytes even with a caller position.
    /// No usable value when `ret` is Unit.
    Call { callee: SymId, args: Box<[Value]>, ret: Ty, caller: Pos },
    /// Address of a function, a Usize, for `CallAt` only. It counts as a call of it for what the
    /// program consists of.
    FnAddr(SymId),
    /// Call the function whose address is the last of `args`, with the others: at most 7 that
    /// are not F64. Their types and `ret` are those of the function.
    CallAt { args: Box<[Value]>, ret: Ty },
    /// Call a libSystem function, with the types of `CFn::sig`.
    CallC { f: CFn, args: Vec<Value> },
    /// See AtomicOp for the operand and ordering contract.
    Atomic { op: AtomicOp, ty: Ty, args: Vec<Value> },
    /// Address of a slot.
    SlotAddr(SlotId),
    /// Address of the bytes of `IrFn::strs[n]`, which must not be written.
    StrAddr(u32),
    /// Address of `IrFn::tables[n]`, a multiple of 8. It must not be written.
    TableAddr(u32),
    /// Read or write a `ty` at `addr + off`. The front end guarantees that the
    /// place exists, is aligned and, for Load, was written before with the same
    /// `ty` (so what is read as a Usize was written as one). Text may also be read and
    /// written as U16, U32 and U64, several bytes at a time at any address. It guarantees that only where the instruction stands: do not move
    /// one above a branch or a check without proof.
    Load { ty: Ty, addr: Value, off: i32 },
    /// Defines no usable value.
    Store { ty: Ty, addr: Value, off: i32, a: Value },
    /// Copy `size` bytes; both addresses are aligned to `align`. The two places
    /// are the same or do not overlap. Bytes may be undefined. No usable value.
    Copy { to: Value, from: Value, size: u32, align: u32 },
    /// Panic unless `index < len`, both Usize, with the message
    /// `index out of bounds: the len is {len} but the index is {index}`. No usable value.
    Bounds { index: Value, len: Value, pos: Pos },
    /// Print `IrFn::strs[n]` to stdout.
    PrintStr(u32),
    /// Print a value to stdout as `{}` would. For F64 that is the shortest text
    /// that reads back as the same number, never with an exponent: `1`, `0.1`,
    /// `-0`, `NaN`, `inf`.
    PrintVal { ty: Ty, a: Value },
    /// Print an F64 as `{:.digits$}` would, which is what C's `%.*f` does
    /// except that Rust writes `NaN`, never with a sign.
    PrintFixed { a: Value, digits: u32 },
    /// Print `len` (Usize) bytes at `addr`; they may contain NUL.
    PrintBytes { addr: Value, len: Value },
    /// Write the text of a value to `buf`, which has room for `FORMAT_ROOM`
    /// bytes, and give its length (Usize). The same text as `PrintVal`; with
    /// `debug`, that of `{:?}`, which differs for F64 only: `1.0`, `1e-7`, `1e16`.
    Format { ty: Ty, a: Value, debug: bool, buf: Value },
    /// The same for `PrintFixed`; the room needed is `FORMAT_ROOM + digits`.
    FormatFixed { a: Value, digits: u32, buf: Value },
    /// Panic with `len` bytes at `addr` as the message. Never returns; the
    /// block ends in `Term::Unreachable`.
    PanicBytes { addr: Value, len: Value, pos: Pos },
}
impl IrFn {
    /// A Landing is for all in its block that can panic, and what is alive changes between
    /// two such instructions. So there is one, and only `Set` may come between them.
    pub fn landings(&self) -> Result<(), String> {
        let landing = |i: &Inst| matches!(i, Inst::CallC { f: CFn::Landing, .. });
        for (k, b) in self.blocks.iter().enumerate() {
            let insts = &self.insts[b.start as usize..b.end as usize];
            let Some(at) = insts.iter().position(landing) else { continue };
            let own = insts[..at].iter().rposition(|i| !matches!(i, Inst::Set(..)));
            if at + 1 != insts.len() || !matches!(b.term, Term::Branch { cond, .. } if cond.0 + 1 == b.end) { return Err(format!("b{k}: a Landing that does not end its block")) }
            if !own.is_some_and(|i| insts[i].can_panic()) { return Err(format!("b{k}: a Landing without an instruction")) }
            if insts.iter().filter(|i| i.can_panic()).count() != 1 { return Err(format!("b{k}: an instruction with the Landing of another")) }
        }
        Ok(())
    }
}
impl Inst {
    /// Can leave the function by a panic. Overflow is checked in debug builds only.
    pub fn can_panic(&self) -> bool {
        match self {
            Inst::Call { .. } | Inst::CallAt { .. } | Inst::PanicBytes { .. } | Inst::Bounds { .. }
            | Inst::PrintVal { .. } | Inst::PrintStr(_) | Inst::PrintFixed { .. } | Inst::PrintBytes { .. } => true,
            Inst::Bin { op: BinOp::Div | BinOp::Rem, ty, .. } if ty.is_int() => true,
            Inst::Neg { trap, .. } | Inst::Bin { trap, .. } => *trap && checked_cleanup(),
            _ => false,
        }
    }
}

// An extra word here is paid by every instruction in every lowered function.
const _: () = assert!(std::mem::size_of::<Inst>() <= 32);

pub const FORMAT_ROOM: u32 = 352;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Term {
    Jump(BlockId),
    Branch { cond: Value, then: BlockId, els: BlockId },
    /// `None` exactly when the function returns Unit.
    Return(Option<Value>),
    /// Panic with `IrFn::strs[msg]`.
    Panic { msg: u32, pos: Pos },
    /// Control cannot reach here; codegen emits `brk`.
    Unreachable,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Block {
    /// Half-open range into `IrFn::insts`. Block ranges never overlap.
    pub start: u32,
    pub end: u32,
    pub term: Term,
    /// How many loops contain this block; a hint for register allocation.
    pub loop_depth: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct IrFn {
    /// Raw dereferences can read the bytes of a store of another type.
    pub raw_access: bool,
    pub sym: SymId,
    /// Parameters are locals 0..param_count. No local has type Unit. A local
    /// that is read before it is set is 0.
    pub locals: Vec<Ty>,
    pub param_count: u32,
    pub ret: Ty,
    pub insts: Vec<Inst>,
    /// Block 0 is the entry.
    pub blocks: Vec<Block>,
    pub slots: Vec<Slot>,
    /// What the types of reference parameters say about memory.
    pub promises: Vec<Promise>,
    /// A load finds what was written there with the same type, or by a copy. Otherwise its value is any, but with this it depends
    /// on the last store or copy to those bytes, of whatever type that is: the function handles enums in which the variants
    /// have different things at one place. It says no more than that, as passes make other types of loads and stores.
    pub mixes: bool,
    /// UTF-8, no terminator included. Only those of `Inst::StrAddr` may contain NUL.
    pub strs: Vec<String>,
    pub tables: Vec<Arc<Table>>,
}
/// Constant data.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Table {
    /// The links to writable statics, each paired with the symbol that owns
    /// the pointee and its required alignment. Several links in one initializer may name the same static.
    pub writable: Vec<(u32, SymId, u32)>,
    pub bytes: Vec<u8>,
    /// Where an address in the table itself stands, in ascending order, all multiples of 8.
    /// `bytes` has its distance from the start of the table there, in 8 bytes.
    pub links: Vec<u32>,
    /// Where the address of a function stands, the same way, but `bytes` has 0 there.
    pub funcs: Vec<(u32, SymId)>,
}

// ---------------------------------------------------------------- Targets

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Arch { Arm64, X64 }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Os { MacOs, Linux, Windows }

/// Compilation target (architecture and operating system).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Platform {
    MacArm64,
    MacX64,
    LinuxArm64,
    LinuxX64,
    WinX64,
}

impl Platform {
    pub const fn host() -> Platform {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        { Platform::MacArm64 }
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        { Platform::MacX64 }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        { Platform::LinuxArm64 }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        { Platform::LinuxX64 }
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        { Platform::WinX64 }
    }

    pub const fn arch(self) -> Arch {
        match self {
            Platform::MacArm64 | Platform::LinuxArm64 => Arch::Arm64,
            Platform::MacX64 | Platform::LinuxX64 | Platform::WinX64 => Arch::X64,
        }
    }

    pub const fn os(self) -> Os {
        match self {
            Platform::MacArm64 | Platform::MacX64 => Os::MacOs,
            Platform::LinuxArm64 | Platform::LinuxX64 => Os::Linux,
            Platform::WinX64 => Os::Windows,
        }
    }

    pub const fn triple(self) -> &'static str {
        match self {
            Platform::MacArm64 => "aarch64-apple-darwin",
            Platform::MacX64 => "x86_64-apple-darwin",
            Platform::LinuxArm64 => "aarch64-unknown-linux-gnu",
            Platform::LinuxX64 => "x86_64-unknown-linux-gnu",
            Platform::WinX64 => "x86_64-pc-windows-msvc",
        }
    }

    /// Segment/page alignment for linked executables.
    pub const fn page_size(self) -> usize {
        match self {
            Platform::MacArm64 => 16384,
            Platform::LinuxArm64 => 65536,
            Platform::MacX64 | Platform::LinuxX64 | Platform::WinX64 => 4096,
        }
    }

    /// Stack guard probe stride in bytes.
    pub const fn probe_size(self) -> u32 {
        match self {
            Platform::MacArm64 => 16384,
            _ => 4096,
        }
    }

    /// Whether this ARM64 target guarantees ARMv8.1-A LSE atomics (`ldaddal`, `casal`).
    /// Baseline `LinuxArm64` (ARMv8.0-A) uses LL/SC (`ldaxr`/`stlxr`) instead.
    /// Each backend lowers `Atomic` instructions itself (and must refuse if not yet implemented).
    pub const fn has_lse(self) -> bool {
        matches!(self, Platform::MacArm64)
    }

    /// Whether code generation and linking for this target are implemented.
    pub fn unwind_sites(self, words: &[u32], pop: u32) -> Vec<(u32, u32)> {
        match self {
            Platform::MacArm64 | Platform::LinuxArm64 => words.iter().enumerate().filter_map(|(i, w)| {
                // BL or BLR. Only direct and indirect calls have return PCs.
                (w >> 26 == 0b100101 || w & 0xffff_fc1f == 0xd63f_0000).then_some(((i as u32 + 1) * 4, pop * 4))
            }).collect(),
            _ => unimplemented!("cleanup for {}", self.triple()),
        }
    }
    pub const fn is_supported(self) -> bool {
        matches!(self, Platform::MacArm64 | Platform::MacX64 | Platform::LinuxArm64 | Platform::LinuxX64 | Platform::WinX64)
    }

    pub fn parse(s: &str) -> Result<Platform, String> {
        match s {
            "aarch64-apple-darwin" => Ok(Platform::MacArm64),
            "x86_64-apple-darwin" => Ok(Platform::MacX64),
            "aarch64-unknown-linux-gnu" => Ok(Platform::LinuxArm64),
            "x86_64-unknown-linux-gnu" => Ok(Platform::LinuxX64),
            "x86_64-pc-windows-msvc" | "x86_64-pc-windows-gnu" => Ok(Platform::WinX64),
            s if s.starts_with("wasm32") => Err(format!("32-bit target `{s}` is not supported yet (usize is 64 bits)")),
            _ => Err(format!(
                "unknown target `{s}`; known targets: aarch64-apple-darwin, x86_64-apple-darwin, \
                 aarch64-unknown-linux-gnu, x86_64-unknown-linux-gnu, x86_64-pc-windows-msvc"
            )),
        }
    }
}

// ---------------------------------------------------------------- Machine code

/// The functions of Windows, as a pattern.
macro_rules! of_windows {
    () => {
        CFn::CreateFileW | CFn::ReadFile | CFn::WriteFile | CFn::CloseHandle | CFn::GetLastError |
        CFn::SetLastError | CFn::GetFileInformationByHandle | CFn::GetFileInformationByHandleEx |
        CFn::SetFileInformationByHandle | CFn::SetFilePointerEx | CFn::FlushFileBuffers | CFn::DuplicateHandle |
        CFn::GetCurrentProcess | CFn::CreateDirectoryW | CFn::RemoveDirectoryW | CFn::DeleteFileW |
        CFn::MoveFileExW | CFn::CopyFileExW | CFn::FindFirstFileExW | CFn::FindNextFileW | CFn::FindClose |
        CFn::GetFinalPathNameByHandleW | CFn::CreateHardLinkW | CFn::SetFileAttributesW | CFn::DeviceIoControl |
        CFn::GetFullPathNameW | CFn::GetCurrentDirectoryW | CFn::SetCurrentDirectoryW | CFn::GetTempPathW |
        CFn::GetModuleFileNameW | CFn::GetModuleHandleW | CFn::FormatMessageW | CFn::GetConsoleMode |
        CFn::GetStdHandle | CFn::GetFileType | CFn::GetEnvironmentVariableW | CFn::GetEnvironmentStringsW |
        CFn::FreeEnvironmentStringsW | CFn::CompareStringOrdinal | CFn::CreateProcessW | CFn::WaitForSingleObject |
        CFn::WaitForMultipleObjects | CFn::GetExitCodeProcess | CFn::TerminateProcess | CFn::CreateNamedPipeW |
        CFn::CreateEventW | CFn::ResetEvent | CFn::GetOverlappedResult | CFn::CancelIo | CFn::GetSystemDirectoryW |
        CFn::GetWindowsDirectoryW | CFn::SetHandleInformation | CFn::WSAStartup | CFn::WSASocketW |
        CFn::WSADuplicateSocketW | CFn::WsSelect | CFn::WsClose | CFn::WsBind | CFn::WsListen | CFn::WsAccept |
        CFn::WsConnect | CFn::WsShutdown | CFn::WsSetOption | CFn::WsGetOption | CFn::WsLocal | CFn::WsPeer |
        CFn::WsRecv | CFn::WsSend | CFn::WsRecvFrom | CFn::WsSendTo | CFn::WsControl | CFn::WsLookup |
        CFn::WsLookupFree | CFn::GetCommandLineW | CFn::CreateWaitableTimerExW | CFn::SetWaitableTimer | CFn::Sleep |
        CFn::QueryPerformanceFrequency | CFn::GetFileAttributesW
    };
}

/// C library functions generated code may call.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Import {
    Printf, Dprintf, Exit, Setvbuf, Snprintf, Strtod, Fmod,
    Floor, Ceil, Trunc, Round, FmaF,
    C(CFn),
}
impl Import {
    pub const COUNT: usize = 12 + CFn::ALL.len();
    pub const ALL: [Import; Import::COUNT] = {
        let mut all = [Import::Printf; Import::COUNT];
        let own = [
            Import::Printf, Import::Dprintf, Import::Exit, Import::Setvbuf, Import::Snprintf, Import::Strtod, Import::Fmod,
            Import::Floor, Import::Ceil, Import::Trunc, Import::Round, Import::FmaF,
        ];
        let mut i = 0;
        while i < Import::COUNT {
            all[i] = if i < own.len() { own[i] } else { Import::C(CFn::ALL[i - own.len()]) };
            i += 1;
        }
        all
    };
    /// Position in `ALL`.
    pub fn index(self) -> usize {
        match self {
            Import::Printf => 0, Import::Dprintf => 1, Import::Exit => 2, Import::Setvbuf => 3,
            Import::Snprintf => 4, Import::Strtod => 5, Import::Fmod => 6,
            Import::Floor => 7, Import::Ceil => 8, Import::Trunc => 9, Import::Round => 10, Import::FmaF => 11,
            Import::C(f) => 12 + f as usize,
        }
    }
    /// Mach-O symbol name for macOS ARM64.
    pub fn symbol(self) -> &'static str { self.symbol_for(Platform::MacArm64) }

    /// Symbol name for `platform`.
    /// Darwin x86-64 needs the 64-bit inode entry points for the shared stat and dirent layouts.
    pub fn symbol_for(self, platform: Platform) -> &'static str {
        match platform.os() {
            Os::MacOs => match self {
                Import::Printf => "_printf", Import::Dprintf => "_dprintf", Import::Exit => "_exit",
                Import::Setvbuf => "_setvbuf",
                Import::Snprintf => "_snprintf", Import::Strtod => "_strtod", Import::Fmod => "_fmod",
                Import::Floor => "_floor", Import::Ceil => "_ceil", Import::Trunc => "_trunc", Import::Round => "_round", Import::FmaF => "_fmaf",
                Import::C(f) => match f {
                    CFn::Open if platform == Platform::MacX64 => "_open",
                    CFn::Fcntl if platform == Platform::MacX64 => "_fcntl",
                    CFn::Stat if platform == Platform::MacX64 => "_stat$INODE64",
                    CFn::Lstat if platform == Platform::MacX64 => "_lstat$INODE64",
                    CFn::Fstat if platform == Platform::MacX64 => "_fstat$INODE64",
                    CFn::Opendir if platform == Platform::MacX64 => "_opendir$INODE64",
                    CFn::Fdopendir if platform == Platform::MacX64 => "_fdopendir$INODE64",
                    CFn::Readdir if platform == Platform::MacX64 => "_readdir$INODE64",
                    CFn::Stdin => "___stdinp", CFn::GetLine => "_fgetln", CFn::Ferror => "_ferror", CFn::Flush => "_fflush",
                    CFn::Errno => "___error", CFn::Stdout => "___stdoutp", CFn::Fwrite => "_fwrite", CFn::Signal => "_signal", CFn::StrerrorR => "_strerror_r",
                    CFn::Stderr => "___stderrp", CFn::Flock => "_flockfile", CFn::Funlock => "_funlockfile", CFn::TryLock => "_ftrylockfile",
                    CFn::Argv => "__NSGetArgv", CFn::Getenv => "_getenv",
                    CFn::Pow => "_pow", CFn::Sin => "_sin", CFn::Cos => "_cos", CFn::Tan => "_tan", CFn::Atan2 => "_atan2",
                    CFn::Exp => "_exp", CFn::Ln => "_log", CFn::Log2 => "_log2", CFn::Log10 => "_log10",
                    CFn::Malloc => "_malloc", CFn::Realloc => "_realloc", CFn::Free => "_free",
                    CFn::Memcpy => "_memcpy", CFn::Memmove => "_memmove", CFn::Memset => "_memset", CFn::Memcmp => "_memcmp",
                    CFn::Calloc => "_calloc", CFn::Write => "_write", CFn::Exit => "_exit", CFn::Strtod => "_strtod",
                    CFn::Asin => "_asin", CFn::Acos => "_acos", CFn::Atan => "_atan", CFn::Sinh => "_sinh", CFn::Cosh => "_cosh", CFn::Tanh => "_tanh", CFn::Asinh => "_asinh", CFn::Acosh => "_acosh",
                    CFn::Exp2 => "_exp2", CFn::ExpM1 => "_expm1", CFn::Ln1p => "_log1p", CFn::Cbrt => "_cbrt", CFn::Hypot => "_hypot", CFn::Fma => "_fma",
                    CFn::Landing | CFn::Resume | CFn::Attempt | CFn::Block => unreachable!(),
                    CFn::ThreadCreate => "_pthread_create",
                    CFn::ThreadJoin => "_pthread_join",
                    CFn::ThreadDetach => "_pthread_detach",
                    CFn::ThreadAttrInit => "_pthread_attr_init",
                    CFn::ThreadAttrStack => "_pthread_attr_setstacksize",
                    CFn::ThreadAttrDrop => "_pthread_attr_destroy",
                    CFn::ThreadName => "_pthread_setname_np",
                    CFn::ThreadNumber => "_pthread_threadid_np",
                    CFn::KeyCreate => "_pthread_key_create",
                    CFn::KeyGet => "_pthread_getspecific",
                    CFn::KeySet => "_pthread_setspecific",
                    CFn::Yield => "_sched_yield",
                    CFn::WaitOn => "___ulock_wait",
                    CFn::WakeOn => "___ulock_wake",
                    CFn::Sysconf => "_sysconf",
                    CFn::AtExit => "_atexit", CFn::RawExit => "__exit",
                    CFn::ThreadSelf => "_pthread_self",
                    CFn::StackOf => "_pthread_get_stackaddr_np",
                    CFn::StackSize => "_pthread_get_stacksize_np",
                    CFn::SigAction => "_sigaction",
                    CFn::SigAltStack => "_sigaltstack",
                    CFn::CopyGet => "_copyfile_state_get",
                    CFn::CopyFree => "_copyfile_state_free",
                    CFn::CopyAlloc => "_copyfile_state_alloc",
                    CFn::CopyFile => "_fcopyfile",
                    CFn::CloneFile => "_fclonefileat",
                    CFn::Fdopendir => "_fdopendir",
                    CFn::Unlinkat => "_unlinkat",
                    CFn::Openat => "_openat",
                    CFn::Getpid => "_getpid",
                    CFn::Kill => "_kill",
                    CFn::Poll => "_poll",
                    CFn::Pipe => "_pipe",
                    CFn::Wait => "_waitpid",
                    CFn::ActionsCwd => "_posix_spawn_file_actions_addchdir_np",
                    CFn::ActionsClose => "_posix_spawn_file_actions_addclose",
                    CFn::ActionsDup => "_posix_spawn_file_actions_adddup2",
                    CFn::ActionsDrop => "_posix_spawn_file_actions_destroy",
                    CFn::ActionsInit => "_posix_spawn_file_actions_init",
                    CFn::Spawn => "_posix_spawnp",
                    CFn::Chdir => "_chdir",
                    CFn::Getcwd => "_getcwd",
                    CFn::Environ => "__NSGetEnviron",
                    CFn::Nanosleep => "_nanosleep",
                    CFn::ClockGetTime => "_clock_gettime",
                    CFn::Fcntl => "___fcntl",
                    CFn::Lseek => "_lseek",
                    CFn::Ftruncate => "_ftruncate",
                    CFn::Fchmod => "_fchmod",
                    CFn::Chmod => "_chmod",
                    CFn::Realpath => "_realpath",
                    CFn::Readlink => "_readlink",
                    CFn::Linkat => "_linkat",
                    CFn::Closedir => "_closedir",
                    CFn::Readdir => "_readdir",
                    CFn::Opendir => "_opendir",
                    CFn::Rename => "_rename",
                    CFn::Rmdir => "_rmdir",
                    CFn::Unlink => "_unlink",
                    CFn::Mkdir => "_mkdir",
                    CFn::Lstat => "_lstat",
                    CFn::Fstat => "_fstat",
                    CFn::Stat => "_stat",
                    CFn::Read => "_read",
                    CFn::Close => "_close",
                    CFn::Open => "___open",
                    CFn::Ungetc => "_ungetc",
                    CFn::Fgetc => "_fgetc",
                    CFn::Isatty => "_isatty",
                    CFn::Socket => "_socket",
                    CFn::Bind => "_bind",
                    CFn::Listen => "_listen",
                    CFn::Accept => "_accept",
                    CFn::Connect => "_connect",
                    CFn::Shutdown => "_shutdown",
                    CFn::Setsockopt => "_setsockopt",
                    CFn::Getsockopt => "_getsockopt",
                    CFn::Getsockname => "_getsockname",
                    CFn::Getpeername => "_getpeername",
                    CFn::Recv => "_recv",
                    CFn::Send => "_send",
                    CFn::Recvfrom => "_recvfrom",
                    CFn::Sendto => "_sendto",
                    CFn::Getaddrinfo => "_getaddrinfo",
                    CFn::Freeaddrinfo => "_freeaddrinfo",
                    CFn::GaiStrerror => "_gai_strerror",
                    CFn::Mmap => "_mmap",
                    CFn::Abort => "_abort",
                    CFn::Confstr => "_confstr",
                    CFn::ExePath => "__NSGetExecutablePath",
                    CFn::AttrFlags => "_posix_spawnattr_setflags",
                    CFn::AttrDefault => "_posix_spawnattr_setsigdefault",
                    CFn::AttrDrop => "_posix_spawnattr_destroy",
                    CFn::AttrInit => "_posix_spawnattr_init",
                    CFn::PosixGetline | CFn::Fsync | CFn::Syscall
                    | CFn::PosixSpawn | CFn::Fork | CFn::Dup2 | CFn::Execve
                    | CFn::ActionsCwdPtr | CFn::Pipe2 | CFn::Accept4 | of_windows!() => "",
                    CFn::Strtof => "_strtof",
                    CFn::PowF => "_powf", CFn::SinF => "_sinf", CFn::CosF => "_cosf", CFn::TanF => "_tanf", CFn::Atan2F => "_atan2f",
                    CFn::ExpF => "_expf", CFn::LnF => "_logf", CFn::Log2F => "_log2f", CFn::Log10F => "_log10f",
                    CFn::AsinF => "_asinf", CFn::AcosF => "_acosf", CFn::AtanF => "_atanf", CFn::SinhF => "_sinhf", CFn::CoshF => "_coshf", CFn::TanhF => "_tanhf", CFn::AsinhF => "_asinhf", CFn::AcoshF => "_acoshf",
                    CFn::Exp2F => "_exp2f", CFn::ExpM1F => "_expm1f", CFn::Ln1pF => "_log1pf", CFn::CbrtF => "_cbrtf", CFn::HypotF => "_hypotf",
                },
            },
            Os::Linux => match self {
                Import::Printf => "printf", Import::Dprintf => "dprintf", Import::Exit => "exit",
                Import::Setvbuf => "setvbuf",
                Import::Snprintf => "snprintf", Import::Strtod => "strtod", Import::Fmod => "fmod",
                Import::Floor => "floor", Import::Ceil => "ceil", Import::Trunc => "trunc", Import::Round => "round", Import::FmaF => "fmaf",
                Import::C(f) => match f {
                    CFn::Stdin => "stdin", CFn::GetLine => "", CFn::Ferror => "ferror", CFn::Flush => "fflush",
                    CFn::Errno => "__errno_location", CFn::Stdout => "stdout", CFn::Fwrite => "fwrite", CFn::Signal => "signal", CFn::StrerrorR => "__xpg_strerror_r",
                    CFn::Stderr => "stderr", CFn::Flock => "flockfile", CFn::Funlock => "funlockfile", CFn::TryLock => "ftrylockfile",
                    CFn::Argv => "", CFn::Getenv => "getenv",
                    CFn::Pow => "pow", CFn::Sin => "sin", CFn::Cos => "cos", CFn::Tan => "tan", CFn::Atan2 => "atan2",
                    CFn::Exp => "exp", CFn::Ln => "log", CFn::Log2 => "log2", CFn::Log10 => "log10",
                    CFn::Malloc => "malloc", CFn::Realloc => "realloc", CFn::Free => "free",
                    CFn::Memcpy => "memcpy", CFn::Memmove => "memmove", CFn::Memset => "memset", CFn::Memcmp => "memcmp",
                    CFn::Calloc => "calloc", CFn::Write => "write", CFn::Exit => "exit", CFn::Strtod => "strtod",
                    CFn::Asin => "asin", CFn::Acos => "acos", CFn::Atan => "atan", CFn::Sinh => "sinh", CFn::Cosh => "cosh", CFn::Tanh => "tanh", CFn::Asinh => "asinh", CFn::Acosh => "acosh",
                    CFn::Exp2 => "exp2", CFn::ExpM1 => "expm1", CFn::Ln1p => "log1p", CFn::Cbrt => "cbrt", CFn::Hypot => "hypot", CFn::Fma => "fma",
                    CFn::Landing | CFn::Resume | CFn::Attempt | CFn::Block => unreachable!(),
                    CFn::ThreadCreate => "pthread_create", CFn::ThreadJoin => "pthread_join", CFn::ThreadDetach => "pthread_detach",
                    CFn::ThreadAttrInit => "pthread_attr_init", CFn::ThreadAttrStack => "pthread_attr_setstacksize", CFn::ThreadAttrDrop => "pthread_attr_destroy",
                    CFn::KeyCreate => "pthread_key_create", CFn::KeyGet => "pthread_getspecific", CFn::KeySet => "pthread_setspecific",
                    CFn::Yield => "sched_yield", CFn::Sysconf => "sysconf", CFn::ThreadSelf => "pthread_self",
                    CFn::SigAction => "sigaction", CFn::SigAltStack => "sigaltstack",
                    // These are not there, or take other arguments. See `threads for target` in pon/src/exec.rs.
                    CFn::AtExit => "__cxa_atexit",
                    CFn::ThreadName | CFn::ThreadNumber | CFn::WaitOn | CFn::WakeOn | CFn::StackOf | CFn::StackSize => "",
                    CFn::Mmap => "mmap", CFn::PosixGetline => "getline",
                    CFn::Fsync => "fsync", CFn::Readlink => "readlink", CFn::Syscall => "syscall",
                    CFn::Fgetc => "fgetc", CFn::Ungetc => "ungetc",
                    CFn::Open => "open", CFn::Close => "close", CFn::Read => "read",
                    CFn::Stat | CFn::Fstat | CFn::Lstat => "",
                    CFn::Mkdir => "mkdir", CFn::Unlink => "unlink", CFn::Rmdir => "rmdir", CFn::Rename => "rename",
                    CFn::Opendir => "opendir", CFn::Readdir => "readdir", CFn::Closedir => "closedir",
                    CFn::Fchmod => "fchmod", CFn::Chmod => "chmod", CFn::Realpath => "realpath", CFn::Linkat => "linkat", CFn::Isatty => "isatty",
                    CFn::Lseek => "lseek", CFn::Ftruncate => "ftruncate", CFn::Fcntl => "fcntl",
                    CFn::ClockGetTime => "clock_gettime", CFn::Nanosleep => "nanosleep",
                    CFn::Environ => "environ", CFn::Getcwd => "getcwd", CFn::Chdir => "chdir",
                    CFn::Spawn => "posix_spawnp",
                    CFn::PosixSpawn => "posix_spawn",
                    CFn::Fork => "fork", CFn::Dup2 => "dup2", CFn::Execve => "execve", CFn::RawExit => "_exit",
                    CFn::ActionsInit => "posix_spawn_file_actions_init",
                    CFn::ActionsDrop => "posix_spawn_file_actions_destroy",
                    CFn::ActionsDup => "posix_spawn_file_actions_adddup2",
                    CFn::ActionsClose => "posix_spawn_file_actions_addclose",
                    CFn::ActionsCwd => "",
                    CFn::ActionsCwdPtr => "posix_spawn_file_actions_addchdir_np",
                    CFn::Wait => "waitpid", CFn::Pipe => "pipe", CFn::Pipe2 => "pipe2", CFn::Poll => "poll", CFn::Kill => "kill", CFn::Getpid => "getpid",
                    CFn::Openat => "openat", CFn::Unlinkat => "unlinkat", CFn::Fdopendir => "fdopendir",
                    CFn::AttrInit => "posix_spawnattr_init", CFn::AttrDrop => "posix_spawnattr_destroy",
                    CFn::AttrDefault => "posix_spawnattr_setsigdefault", CFn::AttrFlags => "posix_spawnattr_setflags",
                    CFn::Strtof => "strtof",
                    CFn::PowF => "powf", CFn::SinF => "sinf", CFn::CosF => "cosf", CFn::TanF => "tanf", CFn::Atan2F => "atan2f",
                    CFn::ExpF => "expf", CFn::LnF => "logf", CFn::Log2F => "log2f", CFn::Log10F => "log10f",
                    CFn::AsinF => "asinf", CFn::AcosF => "acosf", CFn::AtanF => "atanf", CFn::SinhF => "sinhf", CFn::CoshF => "coshf", CFn::TanhF => "tanhf", CFn::AsinhF => "asinhf", CFn::AcoshF => "acoshf",
                    CFn::Exp2F => "exp2f", CFn::ExpM1F => "expm1f", CFn::Ln1pF => "log1pf", CFn::CbrtF => "cbrtf", CFn::HypotF => "hypotf",
                    CFn::Abort => "abort",
                    CFn::Socket => "socket",
                    CFn::Bind => "bind",
                    CFn::Listen => "listen",
                    CFn::Accept => "accept",
                    CFn::Accept4 => "accept4",
                    of_windows!() => "",
                    CFn::Connect => "connect",
                    CFn::Shutdown => "shutdown",
                    CFn::Setsockopt => "setsockopt",
                    CFn::Getsockopt => "getsockopt",
                    CFn::Getsockname => "getsockname",
                    CFn::Getpeername => "getpeername",
                    CFn::Recv => "recv",
                    CFn::Send => "send",
                    CFn::Recvfrom => "recvfrom",
                    CFn::Sendto => "sendto",
                    CFn::Getaddrinfo => "getaddrinfo",
                    CFn::Freeaddrinfo => "freeaddrinfo",
                    CFn::GaiStrerror => "gai_strerror",
                    CFn::CloneFile | CFn::CopyFile | CFn::CopyAlloc | CFn::CopyFree | CFn::CopyGet | CFn::ExePath | CFn::Confstr => "",
                },
            },
            Os::Windows => match self {
                Import::Printf => "printf", Import::Dprintf => "", Import::Exit => "exit",
                Import::Setvbuf => "setvbuf",
                Import::Snprintf => "snprintf", Import::Strtod => "strtod", Import::Fmod => "fmod",
                Import::Floor => "floor", Import::Ceil => "ceil", Import::Trunc => "trunc", Import::Round => "round", Import::FmaF => "fmaf",
                Import::C(f) => match f {
                    CFn::Stdin => "__acrt_iob_func", CFn::GetLine => "", CFn::Ferror => "ferror", CFn::Flush => "fflush",
                    CFn::Errno => "_errno", CFn::Stdout => "__acrt_iob_func", CFn::Fwrite => "fwrite", CFn::Signal => "signal", CFn::StrerrorR => "",
                    CFn::Stderr => "__acrt_iob_func", CFn::Flock => "_lock_file", CFn::Funlock => "_unlock_file", CFn::TryLock => "",
                    CFn::Argv => "__p___argv", CFn::Getenv => "getenv",
                    CFn::Pow => "pow", CFn::Sin => "sin", CFn::Cos => "cos", CFn::Tan => "tan", CFn::Atan2 => "atan2",
                    CFn::Exp => "exp", CFn::Ln => "log", CFn::Log2 => "log2", CFn::Log10 => "log10",
                    CFn::Malloc => "malloc", CFn::Realloc => "realloc", CFn::Free => "free",
                    CFn::Memcpy => "memcpy", CFn::Memmove => "memmove", CFn::Memset => "memset", CFn::Memcmp => "memcmp",
                    CFn::Calloc => "calloc", CFn::Write => "_write", CFn::Exit => "exit", CFn::Strtod => "strtod",
                    CFn::Asin => "asin", CFn::Acos => "acos", CFn::Atan => "atan", CFn::Sinh => "sinh", CFn::Cosh => "cosh", CFn::Tanh => "tanh", CFn::Asinh => "asinh", CFn::Acosh => "acosh",
                    CFn::Exp2 => "exp2", CFn::ExpM1 => "expm1", CFn::Ln1p => "log1p", CFn::Cbrt => "cbrt", CFn::Hypot => "hypot", CFn::Fma => "fma",
                    CFn::Landing | CFn::Resume | CFn::Attempt | CFn::Block => unreachable!(),
                    CFn::Mmap => "VirtualAlloc", CFn::PosixGetline => "",
                    CFn::Strtof => "strtof",
                    CFn::PowF => "powf", CFn::SinF => "sinf", CFn::CosF => "cosf", CFn::TanF => "tanf", CFn::Atan2F => "atan2f",
                    CFn::ExpF => "expf", CFn::LnF => "logf", CFn::Log2F => "log2f", CFn::Log10F => "log10f",
                    CFn::AsinF => "asinf", CFn::AcosF => "acosf", CFn::AtanF => "atanf", CFn::SinhF => "sinhf", CFn::CoshF => "coshf", CFn::TanhF => "tanhf", CFn::AsinhF => "asinhf", CFn::AcoshF => "acoshf",
                    CFn::Exp2F => "exp2f", CFn::ExpM1F => "expm1f", CFn::Ln1pF => "log1pf", CFn::CbrtF => "cbrtf", CFn::HypotF => "hypotf",
                    CFn::Abort => "abort",
                    CFn::Socket => "socket",
                    CFn::Bind => "bind",
                    CFn::Listen => "listen",
                    CFn::Accept => "accept",
                    CFn::Connect => "connect",
                    CFn::Shutdown => "shutdown",
                    CFn::Setsockopt => "setsockopt",
                    CFn::Getsockopt => "getsockopt",
                    CFn::Getsockname => "getsockname",
                    CFn::Getpeername => "getpeername",
                    CFn::Recv => "recv",
                    CFn::Send => "send",
                    CFn::Recvfrom => "recvfrom",
                    CFn::Sendto => "sendto",
                    CFn::Getaddrinfo => "getaddrinfo",
                    CFn::Freeaddrinfo => "freeaddrinfo",
                    CFn::GaiStrerror => "gai_strerror",
                    _ => "", // Darwin-only helpers.
                },
            },
        }
    }

    /// True if this symbol lives in `libm.so.6` on Linux.
    pub fn is_math(self) -> bool {
        matches!(self, Import::Fmod | Import::Floor | Import::Ceil | Import::Trunc | Import::Round | Import::FmaF | Import::C(
            CFn::Pow | CFn::Sin | CFn::Cos | CFn::Tan | CFn::Atan2 | CFn::Exp | CFn::Ln | CFn::Log2 | CFn::Log10
            | CFn::Asin | CFn::Acos | CFn::Atan | CFn::Sinh | CFn::Cosh | CFn::Tanh | CFn::Asinh | CFn::Acosh
            | CFn::Exp2 | CFn::ExpM1 | CFn::Ln1p | CFn::Cbrt | CFn::Hypot | CFn::Fma
            | CFn::PowF | CFn::SinF | CFn::CosF | CFn::TanF | CFn::Atan2F | CFn::ExpF | CFn::LnF | CFn::Log2F | CFn::Log10F
            | CFn::AsinF | CFn::AcosF | CFn::AtanF | CFn::SinhF | CFn::CoshF | CFn::TanhF | CFn::AsinhF | CFn::AcoshF
            | CFn::Exp2F | CFn::ExpM1F | CFn::Ln1pF | CFn::CbrtF | CFn::HypotF
        ))
    }

    /// Before glibc 2.34, these symbols live in a separate library.
    pub fn is_pthread(self) -> bool {
        matches!(self, Import::C(CFn::ThreadCreate | CFn::ThreadJoin | CFn::ThreadDetach
            | CFn::ThreadAttrInit | CFn::ThreadAttrStack | CFn::ThreadAttrDrop | CFn::ThreadSelf
            | CFn::KeyCreate | CFn::KeyGet | CFn::KeySet))
    }

    /// True if this Linux import is optional and allowed to resolve to 0 via `dlsym`.
    pub fn is_weak_linux(self) -> bool {
        matches!(self, Import::C(CFn::ActionsCwdPtr))
    }

    /// True if Linux ELF executables resolve this import once at startup via `dlsym(RTLD_DEFAULT, name)`
    /// (from `libdl.so.2` at baseline version) instead of a versioned `.dynsym` entry, so built
    /// binaries get fast GLIBC_2.27/2.29 libm and optional GLIBC_2.29 `addchdir_np` while only
    /// requiring baseline glibc symbols (zero warnings and full compatibility on glibc >= 2.17).
    pub fn uses_linux_dlsym(self) -> bool {
        self.is_pthread() || matches!(self, Import::C(
            CFn::ActionsCwdPtr
            | CFn::Exp | CFn::Exp2 | CFn::Ln | CFn::Log2 | CFn::Pow
            | CFn::ExpF | CFn::Exp2F | CFn::LnF | CFn::Log2F | CFn::PowF
        ))
    }
}

/// C functions a program can call through `Inst::CallC`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CFn { Pow, Sin, Cos, Tan, Atan2, Exp, Ln, Log2, Log10, Malloc, Realloc, Free, Memcpy, Memmove, Memset, Memcmp,
    Calloc,
    /// write(2), given up to 2^63 bytes. Used for stderr only.
    Write,
    /// Writes out what was printed and ends the program. Never returns.
    Exit,
    /// strtod(text ending in NUL, 0): correctly rounded.
    Strtod,
    Asin, Acos, Atan, Sinh, Cosh, Tanh, Asinh, Acosh, Exp2, ExpM1, Ln1p, Cbrt, Hypot, Fma, Argv, Getenv, Stdin, GetLine, Ferror, Flush, Errno,
    /// The stub returns the address of the stdout variable and changes only x0.
    Stdout, Fwrite, Signal, StrerrorR,
    Fgetc, Ungetc,
    /// Only for the runtime.
    Open,
    Close,
    Read,
    Stat,
    Fstat,
    Lstat,
    Mkdir,
    Unlink,
    Rmdir,
    Rename,
    Opendir,
    Readdir,
    Closedir,
    Fchmod,
    Chmod,
    Realpath,
    Readlink,
    Linkat,
    Lseek,
    Ftruncate,
    Fcntl,
    ClockGetTime,
    Nanosleep,
    Environ,
    Getcwd,
    Chdir,
    Spawn,
    ActionsInit,
    ActionsDrop,
    ActionsDup,
    ActionsClose,
    ActionsCwd,
    Wait,
    Pipe,
    Poll,
    Kill,
    Getpid,
    Openat,
    Unlinkat,
    Fdopendir,
    CloneFile,
    CopyFile,
    CopyAlloc,
    CopyFree,
    CopyGet,
    AttrInit,
    AttrDrop,
    AttrDefault,
    AttrFlags,
    ExePath,
    Confstr,
    Abort,
    Mmap,
    Isatty,
    Socket,
    Bind,
    Listen,
    Accept,
    Connect,
    Shutdown,
    Setsockopt,
    Getsockopt,
    Getsockname,
    Getpeername,
    Recv,
    Send,
    Recvfrom,
    Sendto,
    Getaddrinfo,
    Freeaddrinfo,
    GaiStrerror,
    /// strtof(text ending in NUL, 0): correctly rounded to f32.
    Strtof,
    PowF, SinF, CosF, TanF, Atan2F, ExpF, LnF, Log2F, Log10F,
    AsinF, AcosF, AtanF, SinhF, CoshF, TanhF, AsinhF, AcoshF, Exp2F, ExpM1F, Ln1pF, CbrtF, HypotF,
    Stderr, Flock, Funlock,
    /// `ftrylockfile`: 0 if this thread has the lock now. Not on Windows.
    TryLock,
    /// For threads. The two before `Sysconf` wait until somebody says that a word has changed, and say so.
    ThreadCreate, ThreadJoin, ThreadDetach, ThreadAttrInit, ThreadAttrStack, ThreadAttrDrop, ThreadName, ThreadNumber, KeyCreate, KeyGet, KeySet, Yield, WaitOn, WakeOn, Sysconf, AtExit, ThreadSelf, StackOf, StackSize, SigAction, SigAltStack,
    /// POSIX `getline(char **lineptr, size_t *n, FILE *stream) -> ssize_t` (Linux).
    PosixGetline,
    /// POSIX `fsync(int fd) -> int` (Linux).
    Fsync,
    /// Linux `syscall(long number, ...)` (avoids glibc >= 2.33 `stat`/`lstat`/`fstat` symbols).
    Syscall,
    /// POSIX `posix_spawn(pid, path, actions, attr, argv, envp) -> int` (Linux, no PATH search).
    PosixSpawn,
    /// POSIX `fork() -> pid_t` (Linux `Command::current_dir` fallback without glibc 2.29 `addchdir_np`).
    Fork,
    /// POSIX `dup2(oldfd, newfd) -> int` (Linux).
    Dup2,
    /// POSIX `execve(path, argv, envp) -> int` (Linux).
    Execve,
    /// POSIX `_exit(status)` (Linux child failure exit without flushing C stdio).
    RawExit,
    /// Weak pointer to `posix_spawn_file_actions_addchdir_np` (0 on glibc < 2.29).
    ActionsCwdPtr,
    /// Linux `pipe2(int pipefd[2], int flags) -> int` for atomic `O_CLOEXEC`.
    Pipe2,
    Accept4,
    // Functions of Windows, see `CFn::windows`.
    CreateFileW, ReadFile, WriteFile, CloseHandle, GetLastError, SetLastError, GetFileInformationByHandle,
    GetFileInformationByHandleEx, SetFileInformationByHandle, SetFilePointerEx, FlushFileBuffers,
    DuplicateHandle, GetCurrentProcess, CreateDirectoryW, RemoveDirectoryW, DeleteFileW, MoveFileExW,
    CopyFileExW, FindFirstFileExW, FindNextFileW, FindClose, GetFinalPathNameByHandleW, CreateHardLinkW,
    SetFileAttributesW, DeviceIoControl, GetFullPathNameW, GetCurrentDirectoryW, SetCurrentDirectoryW,
    GetTempPathW, GetModuleFileNameW, GetModuleHandleW, FormatMessageW, GetConsoleMode, GetStdHandle,
    GetFileType, GetEnvironmentVariableW, GetEnvironmentStringsW, FreeEnvironmentStringsW, CompareStringOrdinal,
    CreateProcessW, WaitForSingleObject, WaitForMultipleObjects, GetExitCodeProcess, TerminateProcess,
    CreateNamedPipeW, CreateEventW, ResetEvent, GetOverlappedResult, CancelIo, GetSystemDirectoryW,
    GetWindowsDirectoryW, SetHandleInformation, WSAStartup, WSASocketW, WSADuplicateSocketW, WsSelect, WsClose,
    WsBind, WsListen, WsAccept, WsConnect, WsShutdown, WsSetOption, WsGetOption, WsLocal, WsPeer, WsRecv, WsSend,
    WsRecvFrom, WsSendTo, WsControl, WsLookup, WsLookupFree,
    GetCommandLineW, CreateWaitableTimerExW, SetWaitableTimer, Sleep, QueryPerformanceFrequency, GetFileAttributesW,
    /// Compiler intrinsics, never imported. Landing branches only on a panic
    /// from the preceding instruction. Resume propagates it out of this frame.
    Landing, Resume,
    /// `Runtime::Attempt` and `Runtime::Block`.
    Attempt, Block,
}
impl CFn {
    /// Does it do the same in every run, whatever is in files, variables or elsewhere? What is not known to does not. Standard
    /// output and errors of a test always go to the same kind of place.
    pub fn is_the_same_everywhere(self) -> bool {
        use CFn::*;
        matches!(self, Pow | Sin | Cos | Tan | Atan2 | Exp | Ln | Log2 | Log10 | Asin | Acos | Atan | Sinh | Cosh | Tanh | Exp2 | ExpM1
            | Ln1p | Cbrt | Hypot | Fma | PowF | SinF | CosF | TanF | Atan2F | ExpF | LnF | Log2F | Log10F | AsinF | AcosF | AtanF
            | SinhF | CoshF | TanhF | Asinh | Acosh | AsinhF | AcoshF | Exp2F | ExpM1F | Ln1pF | CbrtF | HypotF | Strtod | Strtof
            | Malloc | Realloc | Calloc | Free | Mmap | Memcpy | Memmove | Memset | Memcmp
            | Stderr | Flock | Funlock | TryLock | KeyCreate | KeyGet | KeySet | AtExit | ThreadSelf | StackOf | StackSize | SigAction | SigAltStack
            | Write | Fwrite | Stdout | Ferror | Flush | Isatty | Errno | StrerrorR | GaiStrerror | Signal | Close | Exit | RawExit | Abort
            | WriteFile | GetStdHandle | GetConsoleMode | GetFileType | GetLastError | SetLastError | FormatMessageW | CloseHandle
            | GetCurrentProcess | GetModuleHandleW | CompareStringOrdinal)
    }
    /// Where Windows has this function, its name there, and how many arguments it takes. Our code gives them all as
    /// `usize`, up to six as they are and more in an array, and takes a `usize`, of which only the bits of the result count.
    pub fn windows(self) -> Option<(Dll, &'static str, usize)> {
        use Dll::*;
        Some(match self {
            CFn::CreateFileW => (Kernel32, "CreateFileW", 7), CFn::ReadFile => (Kernel32, "ReadFile", 5),
            CFn::WriteFile => (Kernel32, "WriteFile", 5), CFn::CloseHandle => (Kernel32, "CloseHandle", 1),
            CFn::GetLastError => (Kernel32, "GetLastError", 0), CFn::SetLastError => (Kernel32, "SetLastError", 1),
            CFn::GetFileInformationByHandle => (Kernel32, "GetFileInformationByHandle", 2),
            CFn::GetFileInformationByHandleEx => (Kernel32, "GetFileInformationByHandleEx", 4),
            CFn::SetFileInformationByHandle => (Kernel32, "SetFileInformationByHandle", 4),
            CFn::SetFilePointerEx => (Kernel32, "SetFilePointerEx", 4),
            CFn::FlushFileBuffers => (Kernel32, "FlushFileBuffers", 1),
            CFn::DuplicateHandle => (Kernel32, "DuplicateHandle", 7),
            CFn::GetCurrentProcess => (Kernel32, "GetCurrentProcess", 0),
            CFn::CreateDirectoryW => (Kernel32, "CreateDirectoryW", 2),
            CFn::RemoveDirectoryW => (Kernel32, "RemoveDirectoryW", 1), CFn::DeleteFileW => (Kernel32, "DeleteFileW", 1),
            CFn::MoveFileExW => (Kernel32, "MoveFileExW", 3), CFn::CopyFileExW => (Kernel32, "CopyFileExW", 6),
            CFn::FindFirstFileExW => (Kernel32, "FindFirstFileExW", 6),
            CFn::FindNextFileW => (Kernel32, "FindNextFileW", 2), CFn::FindClose => (Kernel32, "FindClose", 1),
            CFn::GetFinalPathNameByHandleW => (Kernel32, "GetFinalPathNameByHandleW", 4),
            CFn::CreateHardLinkW => (Kernel32, "CreateHardLinkW", 3),
            CFn::SetFileAttributesW => (Kernel32, "SetFileAttributesW", 2),
            CFn::DeviceIoControl => (Kernel32, "DeviceIoControl", 8),
            CFn::GetFullPathNameW => (Kernel32, "GetFullPathNameW", 4),
            CFn::GetCurrentDirectoryW => (Kernel32, "GetCurrentDirectoryW", 2),
            CFn::SetCurrentDirectoryW => (Kernel32, "SetCurrentDirectoryW", 1),
            CFn::GetTempPathW => (Kernel32, "GetTempPathW", 2),
            CFn::GetModuleFileNameW => (Kernel32, "GetModuleFileNameW", 3),
            CFn::GetModuleHandleW => (Kernel32, "GetModuleHandleW", 1),
            CFn::FormatMessageW => (Kernel32, "FormatMessageW", 7),
            CFn::GetConsoleMode => (Kernel32, "GetConsoleMode", 2), CFn::GetStdHandle => (Kernel32, "GetStdHandle", 1),
            CFn::GetFileType => (Kernel32, "GetFileType", 1),
            CFn::GetEnvironmentVariableW => (Kernel32, "GetEnvironmentVariableW", 3),
            CFn::GetEnvironmentStringsW => (Kernel32, "GetEnvironmentStringsW", 0),
            CFn::FreeEnvironmentStringsW => (Kernel32, "FreeEnvironmentStringsW", 1),
            CFn::CompareStringOrdinal => (Kernel32, "CompareStringOrdinal", 5),
            CFn::CreateProcessW => (Kernel32, "CreateProcessW", 10),
            CFn::WaitForSingleObject => (Kernel32, "WaitForSingleObject", 2),
            CFn::WaitForMultipleObjects => (Kernel32, "WaitForMultipleObjects", 4),
            CFn::GetExitCodeProcess => (Kernel32, "GetExitCodeProcess", 2),
            CFn::TerminateProcess => (Kernel32, "TerminateProcess", 2),
            CFn::CreateNamedPipeW => (Kernel32, "CreateNamedPipeW", 8),
            CFn::CreateEventW => (Kernel32, "CreateEventW", 4), CFn::ResetEvent => (Kernel32, "ResetEvent", 1),
            CFn::GetOverlappedResult => (Kernel32, "GetOverlappedResult", 4), CFn::CancelIo => (Kernel32, "CancelIo", 1),
            CFn::GetSystemDirectoryW => (Kernel32, "GetSystemDirectoryW", 2),
            CFn::GetWindowsDirectoryW => (Kernel32, "GetWindowsDirectoryW", 2),
            CFn::SetHandleInformation => (Kernel32, "SetHandleInformation", 3),
            CFn::WSAStartup => (Ws2, "WSAStartup", 2), CFn::WSASocketW => (Ws2, "WSASocketW", 6),
            CFn::WSADuplicateSocketW => (Ws2, "WSADuplicateSocketW", 3), CFn::WsSelect => (Ws2, "select", 5),
            CFn::WsClose => (Ws2, "closesocket", 1), CFn::WsBind => (Ws2, "bind", 3),
            CFn::WsListen => (Ws2, "listen", 2), CFn::WsAccept => (Ws2, "accept", 3),
            CFn::WsConnect => (Ws2, "connect", 3), CFn::WsShutdown => (Ws2, "shutdown", 2),
            CFn::WsSetOption => (Ws2, "setsockopt", 5), CFn::WsGetOption => (Ws2, "getsockopt", 5),
            CFn::WsLocal => (Ws2, "getsockname", 3), CFn::WsPeer => (Ws2, "getpeername", 3),
            CFn::WsRecv => (Ws2, "recv", 4), CFn::WsSend => (Ws2, "send", 4), CFn::WsRecvFrom => (Ws2, "recvfrom", 6),
            CFn::WsSendTo => (Ws2, "sendto", 6), CFn::WsControl => (Ws2, "ioctlsocket", 3),
            CFn::WsLookup => (Ws2, "getaddrinfo", 4), CFn::WsLookupFree => (Ws2, "freeaddrinfo", 1),
            CFn::GetCommandLineW => (Kernel32, "GetCommandLineW", 0),
            CFn::CreateWaitableTimerExW => (Kernel32, "CreateWaitableTimerExW", 4),
            CFn::SetWaitableTimer => (Kernel32, "SetWaitableTimer", 6), CFn::Sleep => (Kernel32, "Sleep", 1),
            CFn::QueryPerformanceFrequency => (Kernel32, "QueryPerformanceFrequency", 1),
            CFn::GetFileAttributesW => (Kernel32, "GetFileAttributesW", 1),
            _ => return None,
        })
    }
    pub const ALL: [CFn; 256] = [
        CFn::Pow, CFn::Sin, CFn::Cos, CFn::Tan, CFn::Atan2, CFn::Exp, CFn::Ln, CFn::Log2, CFn::Log10,
        CFn::Malloc, CFn::Realloc, CFn::Free, CFn::Memcpy, CFn::Memmove, CFn::Memset, CFn::Memcmp,
        CFn::Calloc, CFn::Write, CFn::Exit, CFn::Strtod,
        CFn::Asin, CFn::Acos, CFn::Atan, CFn::Sinh, CFn::Cosh, CFn::Tanh, CFn::Asinh, CFn::Acosh, CFn::Exp2, CFn::ExpM1, CFn::Ln1p, CFn::Cbrt, CFn::Hypot, CFn::Fma, CFn::Argv, CFn::Getenv, CFn::Stdin, CFn::GetLine, CFn::Ferror, CFn::Flush, CFn::Errno, CFn::Stdout, CFn::Fwrite, CFn::Signal, CFn::StrerrorR, CFn::Fgetc, CFn::Ungetc, CFn::Open, CFn::Close, CFn::Read, CFn::Stat, CFn::Fstat, CFn::Lstat, CFn::Mkdir, CFn::Unlink, CFn::Rmdir, CFn::Rename, CFn::Opendir, CFn::Readdir, CFn::Closedir, CFn::Fchmod, CFn::Chmod, CFn::Realpath, CFn::Readlink, CFn::Linkat, CFn::Lseek, CFn::Ftruncate, CFn::Fcntl, CFn::ClockGetTime, CFn::Nanosleep, CFn::Environ, CFn::Getcwd, CFn::Chdir, CFn::Spawn, CFn::ActionsInit, CFn::ActionsDrop, CFn::ActionsDup, CFn::ActionsClose, CFn::ActionsCwd, CFn::Wait, CFn::Pipe, CFn::Poll, CFn::Kill, CFn::Getpid, CFn::Openat, CFn::Unlinkat, CFn::Fdopendir, CFn::CloneFile, CFn::CopyFile, CFn::CopyAlloc, CFn::CopyFree, CFn::CopyGet, CFn::AttrInit, CFn::AttrDrop, CFn::AttrDefault, CFn::AttrFlags, CFn::ExePath, CFn::Confstr, CFn::Abort, CFn::Mmap, CFn::Isatty,
        CFn::Socket, CFn::Bind, CFn::Listen, CFn::Accept, CFn::Connect, CFn::Shutdown, CFn::Setsockopt, CFn::Getsockopt, CFn::Getsockname, CFn::Getpeername, CFn::Recv, CFn::Send, CFn::Recvfrom, CFn::Sendto, CFn::Getaddrinfo, CFn::Freeaddrinfo, CFn::GaiStrerror,
        CFn::Strtof,
        CFn::PowF, CFn::SinF, CFn::CosF, CFn::TanF, CFn::Atan2F, CFn::ExpF, CFn::LnF, CFn::Log2F, CFn::Log10F,
        CFn::AsinF, CFn::AcosF, CFn::AtanF, CFn::SinhF, CFn::CoshF, CFn::TanhF, CFn::AsinhF, CFn::AcoshF, CFn::Exp2F, CFn::ExpM1F, CFn::Ln1pF, CFn::CbrtF, CFn::HypotF,
        CFn::Stderr, CFn::Flock, CFn::Funlock, CFn::TryLock,
        CFn::ThreadCreate, CFn::ThreadJoin, CFn::ThreadDetach, CFn::ThreadAttrInit, CFn::ThreadAttrStack, CFn::ThreadAttrDrop, CFn::ThreadName, CFn::ThreadNumber, CFn::KeyCreate, CFn::KeyGet, CFn::KeySet, CFn::Yield, CFn::WaitOn, CFn::WakeOn, CFn::Sysconf, CFn::AtExit, CFn::ThreadSelf, CFn::StackOf, CFn::StackSize, CFn::SigAction, CFn::SigAltStack,
        CFn::PosixGetline, CFn::Fsync, CFn::Syscall,
        CFn::PosixSpawn, CFn::Fork, CFn::Dup2, CFn::Execve, CFn::RawExit,
        CFn::ActionsCwdPtr, CFn::Pipe2, CFn::Accept4,
        CFn::CreateFileW, CFn::ReadFile, CFn::WriteFile, CFn::CloseHandle, CFn::GetLastError, CFn::SetLastError,
        CFn::GetFileInformationByHandle, CFn::GetFileInformationByHandleEx, CFn::SetFileInformationByHandle,
        CFn::SetFilePointerEx, CFn::FlushFileBuffers, CFn::DuplicateHandle, CFn::GetCurrentProcess,
        CFn::CreateDirectoryW, CFn::RemoveDirectoryW, CFn::DeleteFileW, CFn::MoveFileExW, CFn::CopyFileExW,
        CFn::FindFirstFileExW, CFn::FindNextFileW, CFn::FindClose, CFn::GetFinalPathNameByHandleW,
        CFn::CreateHardLinkW, CFn::SetFileAttributesW, CFn::DeviceIoControl, CFn::GetFullPathNameW,
        CFn::GetCurrentDirectoryW, CFn::SetCurrentDirectoryW, CFn::GetTempPathW, CFn::GetModuleFileNameW,
        CFn::GetModuleHandleW, CFn::FormatMessageW, CFn::GetConsoleMode, CFn::GetStdHandle, CFn::GetFileType,
        CFn::GetEnvironmentVariableW, CFn::GetEnvironmentStringsW, CFn::FreeEnvironmentStringsW,
        CFn::CompareStringOrdinal, CFn::CreateProcessW, CFn::WaitForSingleObject, CFn::WaitForMultipleObjects,
        CFn::GetExitCodeProcess, CFn::TerminateProcess, CFn::CreateNamedPipeW, CFn::CreateEventW, CFn::ResetEvent,
        CFn::GetOverlappedResult, CFn::CancelIo, CFn::GetSystemDirectoryW, CFn::GetWindowsDirectoryW,
        CFn::SetHandleInformation, CFn::WSAStartup, CFn::WSASocketW, CFn::WSADuplicateSocketW, CFn::WsSelect,
        CFn::WsClose, CFn::WsBind, CFn::WsListen, CFn::WsAccept, CFn::WsConnect, CFn::WsShutdown, CFn::WsSetOption,
        CFn::WsGetOption, CFn::WsLocal, CFn::WsPeer, CFn::WsRecv, CFn::WsSend, CFn::WsRecvFrom, CFn::WsSendTo,
        CFn::WsControl, CFn::WsLookup, CFn::WsLookupFree,
        CFn::GetCommandLineW, CFn::CreateWaitableTimerExW, CFn::SetWaitableTimer, CFn::Sleep, CFn::QueryPerformanceFrequency, CFn::GetFileAttributesW,
    ];
    /// Parameter types and result. The results of Memcpy, Memmove and Memset
    /// repeat the first argument and are dropped. Only the sign of Memcmp's counts.
    pub fn sig(self) -> (&'static [Ty], Ty) {
        use Ty::*;
        match self {
            CFn::Pow | CFn::Atan2 | CFn::Hypot => (&[F64, F64], F64),
            CFn::Fma => (&[F64, F64, F64], F64),
            CFn::Sin | CFn::Cos | CFn::Tan | CFn::Exp | CFn::Ln | CFn::Log2 | CFn::Log10 | CFn::Asin | CFn::Acos | CFn::Atan | CFn::Sinh | CFn::Cosh | CFn::Tanh | CFn::Asinh | CFn::Acosh
                | CFn::Exp2 | CFn::ExpM1 | CFn::Ln1p | CFn::Cbrt => (&[F64], F64),
            CFn::PowF | CFn::Atan2F | CFn::HypotF => (&[F32, F32], F32),
            CFn::SinF | CFn::CosF | CFn::TanF | CFn::ExpF | CFn::LnF | CFn::Log2F | CFn::Log10F | CFn::AsinF | CFn::AcosF | CFn::AtanF | CFn::SinhF | CFn::CoshF | CFn::TanhF | CFn::AsinhF | CFn::AcoshF
                | CFn::Exp2F | CFn::ExpM1F | CFn::Ln1pF | CFn::CbrtF => (&[F32], F32),
            CFn::Fwrite => (&[Usize, Usize, Usize, Usize], Usize),
            CFn::Signal => (&[I32, Usize], Usize),
            CFn::StrerrorR => (&[I32, Usize, Usize], I32),
            CFn::Stderr => (&[], Usize),
            CFn::Flock | CFn::Funlock => (&[Usize], Unit),
            CFn::TryLock => (&[Usize], I32),
            CFn::Argv | CFn::Stdin | CFn::Stdout | CFn::Errno => (&[], Usize),
            CFn::GetLine => (&[Usize, Usize], Usize),
            CFn::Ferror | CFn::Flush => (&[Usize], I32),
            CFn::Getenv | CFn::Malloc => (&[Usize], Usize),
            CFn::Realloc => (&[Usize, Usize], Usize),
            CFn::Free => (&[Usize], Unit),
            CFn::Memcpy | CFn::Memmove => (&[Usize, Usize, Usize], Unit),
            CFn::Memset => (&[Usize, I32, Usize], Unit),
            CFn::Memcmp => (&[Usize, Usize, Usize], I32),
            CFn::Calloc => (&[Usize, Usize], Usize),
            CFn::Write => (&[I32, Usize, Usize], I64),
            CFn::Exit => (&[I32], Unit),
            CFn::Strtod => (&[Usize, Usize], F64),
            CFn::Fgetc => (&[Usize], I32),
            CFn::Ungetc => (&[I32, Usize], I32),
            CFn::Open => (&[Usize, I32, I32], I32),
            CFn::Close | CFn::Isatty => (&[I32], I32),
            CFn::Read => (&[I32, Usize, Usize], I64),
            CFn::Stat => (&[Usize, Usize], I32),
            CFn::Fstat => (&[I32, Usize], I32),
            CFn::Lstat => (&[Usize, Usize], I32),
            CFn::Mkdir => (&[Usize, I32], I32),
            CFn::Unlink => (&[Usize], I32),
            CFn::Rmdir => (&[Usize], I32),
            CFn::Rename => (&[Usize, Usize], I32),
            CFn::Opendir => (&[Usize], Usize),
            CFn::Readdir => (&[Usize], Usize),
            CFn::Closedir => (&[Usize], I32),
            CFn::Fchmod => (&[I32, I32], I32),
            CFn::Chmod => (&[Usize, I32], I32),
            CFn::Realpath => (&[Usize, Usize], Usize),
            CFn::Readlink => (&[Usize, Usize, Usize], I64),
            CFn::Linkat => (&[I32, Usize, I32, Usize, I32], I32),
            CFn::Lseek => (&[I32, I64, I32], I64),
            CFn::Ftruncate => (&[I32, I64], I32),
            CFn::Fcntl => (&[I32, I32, Usize], I32),
            CFn::ClockGetTime => (&[I32, Usize], I32),
            CFn::Nanosleep => (&[Usize, Usize], I32),
            CFn::Environ => (&[], Usize),
            CFn::Getcwd => (&[Usize, Usize], Usize),
            CFn::Chdir => (&[Usize], I32),
            CFn::Spawn => (&[Usize, Usize, Usize, Usize, Usize, Usize], I32),
            CFn::ActionsInit => (&[Usize], I32),
            CFn::ActionsDrop => (&[Usize], I32),
            CFn::ActionsDup => (&[Usize, I32, I32], I32),
            CFn::ActionsClose => (&[Usize, I32], I32),
            CFn::ActionsCwd => (&[Usize, Usize], I32),
            CFn::Wait => (&[I32, Usize, I32], I32),
            CFn::Pipe => (&[Usize], I32),
            CFn::Poll => (&[Usize, U32, I32], I32),
            CFn::Kill => (&[I32, I32], I32),
            CFn::Getpid => (&[], I32),
            CFn::Openat => (&[I32, Usize, I32], I32),
            CFn::Unlinkat => (&[I32, Usize, I32], I32),
            CFn::Fdopendir => (&[I32], Usize),
            CFn::CloneFile => (&[I32, I32, Usize, I32], I32),
            CFn::CopyFile => (&[I32, I32, Usize, I32], I32),
            CFn::CopyAlloc => (&[], Usize),
            CFn::CopyFree => (&[Usize], I32),
            CFn::CopyGet => (&[Usize, I32, Usize], I32),
            CFn::AttrInit => (&[Usize], I32),
            CFn::AttrDrop => (&[Usize], I32),
            CFn::AttrDefault => (&[Usize, Usize], I32),
            CFn::AttrFlags => (&[Usize, I32], I32),
            CFn::ExePath => (&[Usize, Usize], I32),
            CFn::Confstr => (&[I32, Usize, Usize], Usize),
            CFn::Abort | CFn::Resume => (&[], Unit),
            CFn::Landing => (&[], Bool),
            CFn::Attempt => (&[Usize, Usize], I32),
            CFn::Block => (&[], Usize),
            CFn::ThreadCreate => (&[Usize, Usize, Usize, Usize], I32),
            CFn::ThreadJoin => (&[Usize, Usize], I32),
            CFn::ThreadDetach => (&[Usize], I32),
            CFn::ThreadAttrInit => (&[Usize], I32),
            CFn::ThreadAttrStack => (&[Usize, Usize], I32),
            CFn::ThreadAttrDrop => (&[Usize], I32),
            CFn::ThreadName => (&[Usize], I32),
            CFn::ThreadNumber => (&[Usize, Usize], I32),
            CFn::KeyCreate => (&[Usize, Usize], I32),
            CFn::KeyGet => (&[Usize], Usize),
            CFn::KeySet => (&[Usize, Usize], I32),
            CFn::Yield => (&[], I32),
            CFn::WaitOn => (&[U32, Usize, U64, U32], I32),
            CFn::WakeOn => (&[U32, Usize, U64], I32),
            CFn::Sysconf => (&[I32], I64),
            CFn::AtExit => (&[Usize, Usize, Usize], I32),
            CFn::ThreadSelf => (&[], Usize),
            CFn::StackOf => (&[Usize], Usize),
            CFn::StackSize => (&[Usize], Usize),
            CFn::SigAction => (&[I32, Usize, Usize], I32),
            CFn::SigAltStack => (&[Usize, Usize], I32),
            CFn::Socket => (&[I32, I32, I32], I32),
            CFn::Bind | CFn::Connect => (&[I32, Usize, U32], I32),
            CFn::Listen | CFn::Shutdown => (&[I32, I32], I32),
            CFn::Accept | CFn::Getsockname | CFn::Getpeername => (&[I32, Usize, Usize], I32),
            CFn::Setsockopt => (&[I32, I32, I32, Usize, U32], I32),
            CFn::Getsockopt => (&[I32, I32, I32, Usize, Usize], I32),
            CFn::Recv | CFn::Send => (&[I32, Usize, Usize, I32], I64),
            CFn::Recvfrom => (&[I32, Usize, Usize, I32, Usize, Usize], I64),
            CFn::Sendto => (&[I32, Usize, Usize, I32, Usize, U32], I64),
            CFn::Getaddrinfo => (&[Usize, Usize, Usize, Usize], I32),
            CFn::Freeaddrinfo => (&[Usize], Unit),
            CFn::GaiStrerror => (&[I32], Usize),
            CFn::Strtof => (&[Usize, Usize], F32),
            CFn::Mmap => (&[Usize, Usize, I32, I32, I32, I64], Usize),
            CFn::PosixGetline => (&[Usize, Usize, Usize], I64),
            CFn::Fsync => (&[I32], I32),
            CFn::Syscall => (&[I64, Usize, Usize, Usize, Usize, Usize], I64),
            CFn::PosixSpawn => (&[Usize, Usize, Usize, Usize, Usize, Usize], I32),
            CFn::Fork => (&[], I32),
            CFn::Dup2 => (&[I32, I32], I32),
            CFn::Execve => (&[Usize, Usize, Usize], I32),
            CFn::RawExit => (&[I32], Unit),
            CFn::ActionsCwdPtr => (&[], Usize),
            CFn::Pipe2 => (&[Usize, I32], I32),
            CFn::Accept4 => (&[I32, Usize, Usize, I32], I32),
            of_windows!() => {
                const MOST: &[Ty] = &[Usize; 6];
                let n = self.windows().unwrap().2;
                (&MOST[..if n > 6 { 1 } else { n }], Usize)
            }
        }
    }
    /// The result depends on the arguments alone and nothing else happens.
    pub fn is_pure(self) -> bool { self.sig().1.is_float() && !matches!(self, CFn::Strtod | CFn::Strtof) }
}

/// Helper routines emitted once per program by `pon_codegen::runtime`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Runtime {
    /// C-ABI program entry: makes stdout write out every finished line, like
    /// Rust's, calls `Target::Main`, returns 0.
    Start,
    /// Standalone program entry when user code can allocate descriptors.
    StartIo,
    /// Look up a return PC without touching the stack. See pon_codegen.
    FindSite,
    FindCaller,
    /// Resume at the landing pad for the return PC in LR.
    Unwind,
    /// Call the function x0 with x1. Gives 1 if it panics, and 0 if it returns.
    Attempt,
    /// The address of what the runtime knows of this thread, `BLOCK_WORDS` words. See pon_codegen.
    Block,
    /// The end of a program with threads: `exit(w0)` that waits for nobody who holds the lock of stdout, as in Rust. What such a
    /// thread has not written yet is lost.
    End,
    /// Internal; see pon_codegen. Prints to stderr
    /// `panicked at FILE:LINE:COL:\nMESSAGE\n`, then calls exit(101).
    Panic,
    /// Internal; see pon_codegen. Panic for `Bounds`.
    PanicBounds,
    /// Internal; see pon_codegen. Prints the F64 in d0 as `PrintVal` requires.
    PrintF64,
    /// Internal; see pon_codegen. Prints the F32 in s0 as `PrintVal` requires.
    PrintF32,
    /// Internal; see pon_codegen. Panic with a message of any length: `PanicBytes`.
    PanicBytes,
    /// Internal; see pon_codegen. `Format` for F64.
    FormatF64,
    /// Internal; see pon_codegen. `Format` for integers and `bool`.
    FormatInt,
    /// Print x2 bytes at x1, checking for a short write.
    PrintBytes,
    /// Report a failed print, unless the descriptor is closed.
    PrintError,
    /// Terminate with SIGABRT without flushing C stdio buffers.
    Abort,
    /// `CFn::Malloc`, `Realloc` and `Free` of release builds; see `pon_codegen::heap`.
    Malloc, Realloc, Free,
    /// Internal; a part of `Malloc`. It stays the last one, see `COUNT`.
    Refill,
}
impl Runtime { pub const COUNT: usize = Runtime::Refill as usize + 1; }
/// See `Runtime::Block`.
pub const BLOCK_WORDS: usize = 16;
/// Bytes at `Target::Heap`.
pub const HEAP_SIZE: usize = 13 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Target {
    Func(SymId),
    /// The program's `main`.
    Main,
    Import(Import),
    Runtime(Runtime),
    /// `CompiledFn::strs[n]` of the function holding the relocation, NUL-terminated by the linker.
    Str(u32),
    /// `CompiledFn::tables[n]` of the function holding the relocation.
    Table(u32),
    /// Address of two u32: the 1-based source line of the `fn` keyword of the function holding
    /// the relocation, and how far behind this address the NUL-terminated name of its file stands.
    FnLine,
    /// The same for another function, which must be part of the program. Used
    /// for panics in inlined code.
    FnLineOf(SymId),
    /// Address of `HEAP_SIZE` bytes that may be written, all 0 at the start. Only in programs with `Runtime::Malloc`.
    Heap,
    /// Address of an 8-byte writable slot holding `argv` (Linux, initialized by `Runtime::Start`).
    /// On Windows the start of `WIN_STATE` bytes that belong to the functions around those of the system.
    Argv,
    UnwindTable,
    Panicking,
    /// The 8 bytes that hold the address of a function of Windows.
    Win(WinFn),
}
/// See `pon_codegen::shims_for`.
pub const WIN_STATE: usize = 216 + 4096 + 8192 + 2 * 2732 + 16 + 4 * 40;
/// A library of Windows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Dll { Kernel32, Ucrt, Ws2, Synch }
impl Dll {
    pub fn file(self) -> &'static str { match self { Dll::Kernel32 => "kernel32.dll", Dll::Ucrt => "ucrtbase.dll", Dll::Ws2 => "ws2_32.dll", Dll::Synch => "api-ms-win-core-synch-l1-2-0.dll" } }
}
/// A function of one of them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct WinFn { pub dll: Dll, pub name: &'static str }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RelocKind {
    /// ARM64: imm26 of `b` or `bl` (`at` is instruction word index).
    Branch26,
    /// ARM64: imm21 of `adrp` (`at` is instruction word index).
    Page21,
    /// ARM64: imm12 of a 64-bit `add` completing an `adrp` (`at` is instruction word index).
    PageOff12,
    /// x86-64: signed 32-bit PC-relative displacement for `call`/`jmp` (`at` is byte offset of imm32, relative to `at + 4`).
    Disp32,
    /// x86-64: signed 32-bit RIP-relative displacement for `lea`/`mov` (`at` is byte offset of disp32, relative to `at + 4`).
    RipRel32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Reloc {
    /// Word index for ARM64 relocations; byte offset for x86-64 relocations.
    pub at: u32,
    pub kind: RelocKind,
    pub target: Target,
}

/// Machine instructions for one function, keeping ARM64's word vector uncopied.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Code {
    Arm64(Vec<u32>),
    X64(Vec<u8>),
}
impl Default for Code {
    fn default() -> Self { Code::Arm64(Vec::new()) }
}
impl Code {
    pub fn arch(&self) -> Arch {
        match self { Code::Arm64(_) => Arch::Arm64, Code::X64(_) => Arch::X64 }
    }
    pub fn is_empty(&self) -> bool {
        match self { Code::Arm64(w) => w.is_empty(), Code::X64(b) => b.is_empty() }
    }
    pub fn byte_len(&self) -> usize {
        match self { Code::Arm64(w) => w.len() * 4, Code::X64(b) => b.len() }
    }
    pub fn arm64(&self) -> &[u32] {
        match self { Code::Arm64(w) => w, Code::X64(_) => panic!("expected ARM64 code") }
    }
    pub fn arm64_mut(&mut self) -> &mut Vec<u32> {
        match self { Code::Arm64(w) => w, Code::X64(_) => panic!("expected ARM64 code") }
    }
    pub fn x64(&self) -> &[u8] {
        match self { Code::X64(b) => b, Code::Arm64(_) => panic!("expected x86-64 code") }
    }
    pub fn x64_mut(&mut self) -> &mut Vec<u8> {
        match self { Code::X64(b) => b, Code::Arm64(_) => panic!("expected x86-64 code") }
    }
}

/// The instruction after a tracked call, in bytes from the function entry.
/// After inlining, the original caller still supplies the source line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Caller { pub at: u32, pub func: SymId, pub pos: Pos }

/// Position-independent machine code for one function. Immediates covered by a relocation are zero.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CompiledFn {
    /// Byte offsets from function entry. Return PC and its cold continuation.
    pub unwind: Vec<(u32, u32)>,
    pub callers: Vec<Caller>,
    /// For routines on x86-64 that have a frame only in a part of their code: from where to where, `u32::MAX` for the end.
    pub frames: Vec<(u32, u32)>,
    pub code: Code, pub relocs: Vec<Reloc>, pub strs: Vec<Vec<u8>>, pub tables: Vec<Arc<Table>> }

/// Everything needed to lay out a program, in order.
pub struct Program<'a> {
    /// The names of the source files as panics show them, that of the program first.
    pub files: Vec<&'a str>,
    pub funcs: Vec<ProgramFn<'a>>,
    pub runtime: &'a [(Runtime, CompiledFn)],
    /// Function that `Target::Main` refers to.
    pub main: SymId,
}
/// `file`: a position in `Program::files`.
pub struct ProgramFn<'a> { pub sym: SymId, pub file: u32, pub line: u32, pub code: &'a CompiledFn }

// ---------------------------------------------------------------- Diagnostics

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diag {
    /// Stable kebab-case identifier, such as "type-mismatch".
    pub code: &'static str,
    pub message: String,
    /// Byte range. Relative to the item's first byte when returned by
    /// `lower_fn`, and to the file when returned by `scan`.
    pub start: u32,
    pub end: u32,
    /// Exact replacement text, when one fix is clearly right.
    pub fix: Option<Fix>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fix { pub description: String, pub start: u32, pub end: u32, pub replacement: String }

#[test]
fn import_tables() {
    for (i, f) in Import::ALL.into_iter().enumerate() {
        assert_eq!(f.index(), i, "{f:?}");
        if let Import::C(c) = f { assert_eq!(CFn::ALL[c as usize], c) }
    }
    // Two paths to a symbol still need distinct table entries.
    for (direct, c) in [(Import::Exit, CFn::Exit), (Import::Strtod, CFn::Strtod)] {
        assert_eq!(direct.symbol(), Import::C(c).symbol());
        assert_ne!(direct.index(), Import::C(c).index());
    }
    for p in [Platform::MacArm64, Platform::MacX64, Platform::LinuxArm64, Platform::LinuxX64, Platform::WinX64] {
        assert_eq!(Platform::parse(p.triple()).unwrap(), p);
    }
    assert!(Platform::parse("wasm32-wasip1").unwrap_err().contains("32-bit"));
}
