//! Where the names of Rust's library are, and what `use` brings into a file or block.
use crate::item::unexpected;
use crate::modules::Space;
use crate::lex::{Lexer, T};
use crate::{Sig, Sigs, diag};
use pon_ir::Diag;
use std::borrow::Cow;

/// The modules of Rust's library, and the names in them that Pon has. All of `std.pon` is in one
/// place, so what has the name of something else gets another there, which stands after a `=`.
/// `!`: something that the compiler itself recognises by its path.
const MODULES: &[(&str, &str)] = &[
    ("std::any", "Any TypeId type_name type_name_of_val"),
    ("std::clone", "Clone"),
    ("std::cmp", "Ordering Reverse PartialEq Eq PartialOrd Ord max min max_by min_by max_by_key min_by_key"),
    ("std::default", "Default"),
    ("std::f64::consts", "PI! TAU! E! SQRT_2! LN_2! LN_10! LOG2_E! LOG2_10! LOG10_E! LOG10_2! FRAC_PI_2! FRAC_PI_3! FRAC_PI_4! FRAC_PI_6! FRAC_PI_8! FRAC_1_PI! FRAC_2_PI! FRAC_1_SQRT_2! FRAC_2_SQRT_PI! GOLDEN_RATIO! EULER_GAMMA!"),
    ("std::f32::consts", "PI! TAU! E! SQRT_2! LN_2! LN_10! LOG2_E! LOG2_10! LOG10_E! LOG10_2! FRAC_PI_2! FRAC_PI_3! FRAC_PI_4! FRAC_PI_6! FRAC_PI_8! FRAC_1_PI! FRAC_2_PI! FRAC_1_SQRT_2! FRAC_2_SQRT_PI! GOLDEN_RATIO! EULER_GAMMA!"),
    ("std::i8", "MIN! MAX!"),
    ("std::i16", "MIN! MAX!"),
    ("std::i32", "MIN! MAX!"),
    ("std::i64", "MIN! MAX!"),
    ("std::i128", "MIN! MAX!"),
    ("std::isize", "MIN! MAX!"),
    ("std::u8", "MIN! MAX!"),
    ("std::u16", "MIN! MAX!"),
    ("std::u32", "MIN! MAX!"),
    ("std::u64", "MIN! MAX!"),
    ("std::u128", "MIN! MAX!"),
    ("std::usize", "MIN! MAX!"),
    ("std::f32", "MIN! MAX! EPSILON! INFINITY! NEG_INFINITY! NAN! MIN_POSITIVE! RADIX! MANTISSA_DIGITS! DIGITS! MIN_EXP! MAX_EXP! MIN_10_EXP! MAX_10_EXP!"),
    ("std::f64", "MIN! MAX! EPSILON! INFINITY! NEG_INFINITY! NAN! MIN_POSITIVE! RADIX! MANTISSA_DIGITS! DIGITS! MIN_EXP! MAX_EXP! MIN_10_EXP! MAX_10_EXP!"),
    ("std::char", "ToUppercase ToLowercase EscapeDebug=CharEscapeDebug EscapeDefault=CharEscapeDefault EscapeUnicode=CharEscapeUnicode CharTryFromError TryFromCharError ParseCharError from_u32=char_from_u32 from_digit=char_from_digit MAX! REPLACEMENT_CHARACTER! decode_utf16 DecodeUtf16 DecodeUtf16Error"),
    ("std::ascii", "escape_default=escape_byte EscapeDefault=EscapeByte"),
    ("std::array", "IntoIter=ArrayIter from_fn=from_fn_array TryFromSliceError from_ref=array_from_ref from_mut=array_from_mut repeat=array_repeat"),
    ("std::borrow", "Borrow BorrowMut Cow ToOwned"),
    ("std::collections", "BTreeMap BTreeSet HashMap HashSet BinaryHeap VecDeque LinkedList TryReserveError"),
    ("std::boxed", "Box"),
    ("std::collections::vec_deque", "VecDeque Iter=DequeIter IterMut=DequeIterMut IntoIter=DequeIntoIter Drain=DequeDrain"),
    ("std::collections::linked_list", "LinkedList Iter=LinkedIter IterMut=LinkedIterMut IntoIter=LinkedIntoIter ExtractIf=LinkedExtractIf"),
    ("std::collections::binary_heap", "BinaryHeap PeekMut Iter=HeapIter IntoIter=HeapIntoIter Drain=HeapDrain"),
    ("std::collections::btree_map", "BTreeMap Entry=BTreeEntry VacantEntry=BTreeVacant OccupiedEntry=BTreeOccupied Iter=BTreeIter IterMut=BTreeIterMut IntoIter=BTreeIntoIter Keys=BTreeKeys Values=BTreeValues ValuesMut=BTreeValuesMut IntoKeys=BTreeIntoKeys IntoValues=BTreeIntoValues Range=BTreeRange RangeMut=BTreeRangeMut ExtractIf=BTreeExtractIf"),
    ("std::collections::btree_set", "BTreeSet Iter=BTreeSetIter IntoIter=BTreeSetIntoIter Range=BTreeSetRange ExtractIf=BTreeSetExtractIf Union=BTreeUnion Intersection=BTreeIntersection Difference=BTreeDifference SymmetricDifference=BTreeSymmetricDifference"),
    ("std::collections::hash_map", "HashMap DefaultHasher RandomState Entry=HashEntry VacantEntry=HashVacant OccupiedEntry=HashOccupied Iter=HashIter IterMut=HashIterMut IntoIter=HashIntoIter Keys=HashKeys Values=HashValues ValuesMut=HashValuesMut IntoKeys=HashIntoKeys IntoValues=HashIntoValues Drain=HashDrain ExtractIf=HashExtractIf"),
    ("std::collections::hash_set", "HashSet Iter=HashSetIter IntoIter=HashSetIntoIter Drain=HashSetDrain ExtractIf=HashSetExtractIf"),
    ("std::convert", "AsMut AsRef From Into TryFrom TryInto Infallible identity"),
    ("std::env", "args Args args_os ArgsOs var VarError vars Vars vars_os VarsOs var_os current_dir set_current_dir current_exe temp_dir split_paths SplitPaths join_paths JoinPathsError"),
    ("std::env::consts", "OS=ENV_OS ARCH=ENV_ARCH FAMILY=ENV_FAMILY EXE_SUFFIX=ENV_EXE_SUFFIX EXE_EXTENSION=ENV_EXE_EXTENSION DLL_PREFIX=ENV_DLL_PREFIX DLL_SUFFIX=ENV_DLL_SUFFIX DLL_EXTENSION=ENV_DLL_EXTENSION"),
    ("std::error", "Error"),
    ("std::fmt", "Debug Display LowerHex UpperHex Octal Binary LowerExp UpperExp Write=FmtWrite Formatter Arguments write=fmt_write format=fmt_format from_fn=fmt_from_fn FromFn=FmtFromFn Result=FmtResult Error=FmtError Alignment DebugStruct DebugTuple DebugList DebugSet DebugMap"),
    ("std::fs", "File OpenOptions Metadata FileType ReadDir DirEntry Permissions DirBuilder read=fs_read read_to_string=fs_string write=fs_write create_dir create_dir_all remove_file remove_dir remove_dir_all rename copy=fs_copy metadata symlink_metadata read_dir exists canonicalize read_link hard_link set_permissions"),
    ("std::path", "Path PathBuf Display=PathDisplay Component PrefixComponent Prefix=PathPrefix Components Ancestors Iter=PathIter StripPrefixError MAIN_SEPARATOR MAIN_SEPARATOR_STR is_separator absolute"),
    ("std::ffi", "OsStr OsString"),
    ("std::time", "Instant Duration SystemTime SystemTimeError TryFromFloatSecsError UNIX_EPOCH"),
    ("std::panic", "catch_unwind resume_unwind panic_any AssertUnwindSafe UnwindSafe RefUnwindSafe"),
    ("std::thread", "sleep spawn LocalKey AccessError scope Scope ScopedJoinHandle Builder park_timeout available_parallelism JoinHandle Thread ThreadId park yield_now panicking current=current_thread Result=ThreadResult"),
    ("std::hash", "Hash Hasher DefaultHasher BuildHasher BuildHasherDefault RandomState"),
    ("std::io", "stdin stdout stderr Stderr StderrLock empty=io_empty Empty=IoEmpty repeat=io_repeat Repeat=IoRepeat copy=io_copy sink=io_sink Sink Bytes=IoBytes Split=IoSplit Take=IoTake Chain=IoChain Stdin Stdout StdinLock StdoutLock Lines=IoLines Read BufRead Write=IoWrite BufWriter BufReader LineWriter Cursor Seek SeekFrom IntoInnerError ErrorKind Error=IoError Result=IoResult IsTerminal read_to_string"),
    ("std::io::prelude", "BufRead Read Seek Write=IoWrite"),
    ("std::iter", "Iterator IntoIterator DoubleEndedIterator ExactSizeIterator Extend FromIterator Sum Product Map Filter FilterMap Inspect Enumerate Zip Chain Rev Take Skip StepBy TakeWhile SkipWhile MapWhile Scan FlatMap Flatten Peekable Fuse Cycle Copied Cloned Once Empty Repeat RepeatWith RepeatN OnceWith FromFn Successors repeat_n once_with once empty repeat repeat_with from_fn successors zip chain FusedIterator"),
    ("std::marker", "Copy Sized Send Sync PhantomData"),
    ("std::hint", "black_box spin_loop cold_path select_unpredictable"),
    ("std::mem", "drop swap=mem_swap replace=mem_replace take=mem_take forget=mem_forget needs_drop size_of size_of_val align_of align_of_val discriminant Discriminant zeroed=mem_zeroed ManuallyDrop MaybeUninit"),
    ("std::net", "IpAddr Ipv4Addr Ipv6Addr SocketAddr SocketAddrV4 SocketAddrV6 ToSocketAddrs TcpStream TcpListener UdpSocket Shutdown AddrParseError Incoming"),
    ("std::num", "TryFromIntError ParseIntError ParseFloatError IntErrorKind Wrapping Saturating NonZeroU8 NonZeroU16 NonZeroU32 NonZeroU64 NonZeroU128 NonZeroUsize NonZeroI8 NonZeroI16 NonZeroI32 NonZeroI64 NonZeroI128 NonZeroIsize NonZero FpCategory"),
    ("std::option", "Option! Iter=OptionIter IterMut=OptionIterMut IntoIter=OptionIntoIter"),
    ("std::ops", "Add Sub Mul Div Rem BitAnd BitOr BitXor Shl Shr Neg Not AddAssign SubAssign MulAssign DivAssign RemAssign BitAndAssign BitOrAssign BitXorAssign ShlAssign ShrAssign Fn FnMut FnOnce Range RangeInclusive RangeFrom RangeTo RangeToInclusive RangeFull RangeBounds Bound ControlFlow Index IndexMut Deref DerefMut Drop"),
    ("std::process", "exit! abort! ExitCode ExitStatus Command CommandArgs CommandEnvs Stdio Output Child ChildStdin ChildStdout ChildStderr id=process_id"),
    ("std::ptr", "eq=ptr_eq null null_mut NonNull read=ptr_read write=ptr_write copy=ptr_copy copy_nonoverlapping=ptr_copy_apart swap=ptr_swap replace=ptr_replace drop_in_place read_unaligned write_unaligned read_volatile write_volatile write_bytes addr_eq from_ref=ptr_from_ref from_mut=ptr_from_mut dangling dangling_mut"),
    ("std::sync", "Arc Weak=ArcWeak Mutex MutexGuard Condvar WaitTimeoutResult RwLock RwLockReadGuard RwLockWriteGuard Barrier BarrierWaitResult Once=SyncOnce OnceState OnceLock LazyLock PoisonError TryLockError LockResult TryLockResult"),
    ("std::sync::mpsc", "channel sync_channel Sender SyncSender Receiver TrySendError SendError RecvError TryRecvError RecvTimeoutError Iter=ChannelIter TryIter=ChannelTryIter IntoIter=ChannelIntoIter"),
    ("std::rc", "Rc Weak"),
    ("std::cell", "Cell RefCell UnsafeCell Ref RefMut BorrowError BorrowMutError OnceCell LazyCell"),
    ("std::result", "Result! Iter=ResultIter IterMut=ResultIterMut IntoIter=ResultIntoIter"),
    ("std::slice", "GetDisjointMutError from_raw_parts from_raw_parts_mut from_ref=slice_from_ref from_mut=slice_from_mut Iter IterMut Windows Chunks ChunksMut ChunksExact ChunksExactMut RChunks RChunksMut RChunksExact RChunksExactMut ChunkBy Split=SliceSplit SplitMut=SliceSplitMut SplitInclusive=SliceSplitInclusive SplitInclusiveMut=SliceSplitInclusiveMut RSplit=SliceRSplit RSplitMut=SliceRSplitMut SplitN=SliceSplitN SplitNMut=SliceSplitNMut RSplitN=SliceRSplitN RSplitNMut=SliceRSplitNMut EscapeAscii ArrayWindows ChunkByMut"),
    ("std::str", "FromStr from_utf8 from_utf8_mut from_utf8_unchecked Utf8Error ParseBoolError Chars CharIndices Bytes Lines Split SplitN SplitWhitespace SplitAsciiWhitespace SplitTerminator SplitInclusive RSplit RSplitN RSplitTerminator MatchIndices Matches RMatchIndices RMatches EscapeDebug=StrEscapeDebug EscapeDefault=StrEscapeDefault EscapeUnicode=StrEscapeUnicode EncodeUtf16 Utf8Chunks Utf8Chunk"),
    ("std::string", "String! FromUtf8Error ToString Drain=DrainText FromUtf16Error ParseError=Infallible"),
    ("std::vec", "Vec! IntoIter Drain Splice ExtractIf"),
    ("std::sync::atomic", "Ordering=AtomicOrdering AtomicPtr AtomicBool AtomicU8 AtomicU16 AtomicU32 AtomicU64 AtomicUsize AtomicI8 AtomicI16 AtomicI32 AtomicI64 AtomicIsize fence compiler_fence"),
];
/// The types whose names mean themselves everywhere, with their modules.
const PLAIN: [&str; 4] = ["std::option::Option", "std::result::Result", "std::string::String", "std::vec::Vec"];
/// The first name of a path and what follows. Nearly every name that is looked up comes through here.
#[inline]
pub fn cut(path: &str) -> Option<(&str, &str)> {
    let b = path.as_bytes();
    let i = (1..b.len()).find(|&i| b[i] == b':' && b[i - 1] == b':')?;
    Some((&path[..i - 1], &path[i + 1..]))
}
/// A path without the module of such a type.
pub fn plain(path: &str) -> &str {
    let is = |p: &&&str| path.strip_prefix(**p).is_some_and(|r| r.is_empty() || r.starts_with("::"));
    PLAIN.iter().find(is).map_or(path, |p| &path[p.rfind("::").map_or(0, |i| i + 2)..])
}
/// What can be named without its module.
macro_rules! prelude {
    ($($name:literal),*) => {
        #[cfg(test)] const PRELUDE: &[&str] = &[$($name),*];
        pub fn is_prelude(name: &str) -> bool { matches!(name, $($name)|*) }
    };
}
prelude!("Box", "Clone", "Copy", "Sized", "Send", "Sync", "PartialEq", "Eq", "PartialOrd", "Ord", "Default", "Fn", "FnMut", "FnOnce", "ToString", "ToOwned", "Iterator", "IntoIterator", "DoubleEndedIterator", "ExactSizeIterator", "Extend", "FromIterator", "From", "Into", "AsMut", "AsRef", "TryFrom", "TryInto", "Drop", "drop", "size_of", "size_of_val", "align_of", "align_of_val");

fn all() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> { MODULES.iter().flat_map(of_module) }
/// How many names the library has.
const COUNT: usize = {
    let (mut n, mut m) = (0, 0);
    while m < MODULES.len() {
        let names = MODULES[m].1.as_bytes();
        let mut i = 0;
        n += 1;
        while i < names.len() { if names[i] == b' ' { n += 1 } i += 1 }
        m += 1;
    }
    n
};
/// Where the names begin: the module, and the place in its text.
static PLACES: [(u16, u16); COUNT] = {
    let mut out = [(0, 0); COUNT];
    let (mut n, mut m) = (0, 0);
    while m < MODULES.len() {
        let names = MODULES[m].1.as_bytes();
        let mut i = 0;
        while i < names.len() {
            if i == 0 || names[i - 1] == b' ' { out[n] = (m as u16, i as u16); n += 1 }
            i += 1;
        }
        m += 1;
    }
    out
};
const SLOTS: usize = (COUNT * 2).next_power_of_two();
/// Where a name can be found by the hash of its module and its own: its number in `PLACES` and one more, or 0.
static INDEX: [u16; SLOTS] = {
    let mut out = [0; SLOTS];
    let mut n = 0;
    while n < COUNT {
        let (m, from) = PLACES[n];
        let names = MODULES[m as usize].1.as_bytes();
        let mut slot = slot(MODULES[m as usize].0.as_bytes(), names.split_at(from as usize).1);
        while out[slot] != 0 { slot = (slot + 1) % SLOTS }
        n += 1;
        out[slot] = n as u16;
    }
    out
};
/// Where to begin to look for the name that this text begins with.
const fn slot(module: &[u8], name: &[u8]) -> usize {
    let mut h = crate::lex::hash(module) as u64;
    let mut i = 0;
    while i < name.len() && !matches!(name[i], b' ' | b'=' | b'!') { h = (h.rotate_left(9) ^ name[i] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); i += 1 }
    (h >> 40) as usize % SLOTS
}
fn of_module((module, names): &'static (&'static str, &'static str)) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    names.split(' ').map(|n| {
        let (name, flat) = n.split_once('=').unwrap_or_else(|| n.strip_suffix('!').map_or((n, n), |n| (n, "")));
        (*module, name, flat)
    })
}
/// What the name with this path is called in `std.pon`, or "" if the compiler does it.
pub fn find(path: &str) -> Option<&'static str> {
    let cut = path.as_bytes().windows(2).rposition(|w| w == b"::")?;
    if path.bytes().any(|c| matches!(c, b' ' | b'=' | b'!')) { return None }
    let (module, name) = (&path[..cut], &path[cut + 2..]);
    let mut at = slot(module.as_bytes(), name.as_bytes());
    while INDEX[at] != 0 {
        let (m, from) = PLACES[INDEX[at] as usize - 1];
        let (of, names) = MODULES[m as usize];
        if of == module && let Some(rest) = names[from as usize..].strip_prefix(name) {
            if of == "std::net" { crate::instance::load_net(); }
            match rest.as_bytes().first() {
                None | Some(b' ') => return Some(&names[from as usize..][..name.len()]),
                Some(b'!') => return Some(""),
                Some(b'=') => return rest[1..].split(' ').next(),
                _ => {}
            }
        }
        at = (at + 1) % SLOTS;
    }
    None
}
/// How something of `std.pon` is called in a message. If it has another name there, the module comes before it.
pub fn shown(name: &str) -> Cow<'_, str> {
    static RENAMED: std::sync::OnceLock<Vec<(&str, &str, &str)>> = std::sync::OnceLock::new();
    let renamed = RENAMED.get_or_init(|| all().filter(|(_, n, flat)| n != flat && !flat.is_empty()).collect());
    let other = renamed.iter().find(|(_, _, flat)| *flat == name);
    if let Some(s) = crate::families::shown(name) { return s.into() }
    other.map_or(name.into(), |(m, n, _)| format!("{}::{n}", crate::written::last(m)).into())
}
/// The same with its path.
pub fn whole(name: &str) -> Cow<'_, str> { all().find(|(_, _, flat)| *flat == name).map_or(name.into(), |(m, n, _)| format!("{m}::{n}").into()) }
/// The names that everything in a path of the library means.
pub fn inside(path: &str) -> Vec<&'static str> {
    if let Some(of) = path.strip_prefix("core::").filter(|of| in_core(of)) {
        let mut all = inside(&as_std(path));
        all.retain(|n| in_core(&format!("{of}::{n}")));
        return all;
    }
    if path == "std::net" { crate::instance::load_net(); }
    if let Some(Sig::Struct(s)) = find(path).and_then(crate::instance::std_item).map(|f| f.1) { return s.variants.iter().flatten().map(|v| &*v.name).collect() }
    let mut all: Vec<_> = MODULES.iter().filter(|m| m.0 == path).flat_map(of_module).map(|(_, n, _)| n).collect();
    // The modules in it are names too: `hash_map` with `use std::collections::*`.
    for (m, _) in MODULES {
        let Some(name) = m.strip_prefix(path).and_then(|r| r.strip_prefix("::")).and_then(|r| r.split("::").next()) else { continue };
        if !all.contains(&name) { all.push(name) }
    }
    all
}
/// Can `path::{self}` be written for this one of the library?
pub fn holds(path: &str) -> bool {
    let path = &*as_std(path);
    is_module(path) || matches!(plain(path), "Option" | "Result") || matches!(find(path).and_then(crate::instance::std_item), Some((_, sig)) if sig.holds())
}
pub fn not_itself(path: &str) -> String { format!("`{{self}}` and `{{}}` can only stand after a module, an enum or a trait, and `{path}` is none; leave them out") }
/// Is there something in the library with this path?
pub fn exists(path: &str) -> bool { let path = &*as_std(path); find(path).is_some() || is_module(path) || path.rsplit_once("::").is_some_and(|(of, name)| inside(of).contains(&name)) }
/// Is what has this path in the library known in this space? One that is not there counts as a type.
pub fn is_in(path: &str, space: Space) -> bool { spaces(path)[space as usize] }
/// The same for types and for values.
pub fn spaces(path: &str) -> [bool; 2] {
    let path = &*as_std(path);
    let made = |form: crate::Form| [true, form != crate::Form::Named];
    match find(path) {
        // Constants have no small letters, and functions no large ones.
        Some("") => {
            let name = crate::written::last(path);
            let is_type = name.contains(|c: char| c.is_ascii_lowercase()) && name.contains(|c: char| c.is_ascii_uppercase());
            [is_type, !is_type]
        }
        Some(flat) => match crate::instance::std_item(flat) {
            Some((_, Sig::Fn(_) | Sig::Const(_))) => [false, true],
            Some((_, Sig::Struct(s))) if s.variants.is_none() => [true, made(s.form)[1] && !s.is_closed()],
            _ => [true, false],
        },
        None if is_module(path) => [true, false],
        None => match path.rsplit_once("::").and_then(|p| find(p.0)).and_then(crate::instance::std_item) {
            Some((_, Sig::Struct(s))) if let Some(v) = s.variants.iter().flatten().find(|v| *v.name == *crate::written::last(path)) => made(v.form),
            _ => [true, false],
        },
    }
}
pub fn is_module(path: &str) -> bool { MODULES.iter().any(|(m, _)| m.strip_prefix(path).is_some_and(|r| r.is_empty() || r.starts_with("::"))) }
/// The module of the library that has a path ending in this.
pub fn module_of(name: &str) -> Option<&'static str> { MODULES.iter().map(|m| m.0).find(|m| m.strip_suffix(name).is_some_and(|r| r.ends_with("::"))) }
/// The path of what this name means without any `use`, if that is something of the library.
pub fn everywhere(name: &str) -> Option<String> {
    match name { "Some" | "None" => Some(format!("std::option::Option::{name}")), "Ok" | "Err" => Some(format!("std::result::Result::{name}")), "std" | "core" => Some("std".into()), _ if let Some(p) = PLAIN.iter().find(|p| crate::written::last(p) == name) => Some(p.to_string()), _ => is_prelude(name).then(|| item_of(name)).flatten() }
}
/// The path of the first item of the library with this name.
pub fn item_of(name: &str) -> Option<String> { all().find(|(_, n, _)| *n == name).map(|(m, n, _)| format!("{m}::{n}")) }
/// The name of what `path::{}` brings: as with `path as _`, the functions of a trait are known there, but whatever stands
/// before that `use`, no `*` elsewhere brings them on.
pub const NOTHING: &str = "{}";
/// Something that `use` brings in: the name there, where that stands, and the path. If that is
/// everything in the path, the name is empty. `itself`: it was written as `path::{self}`, which only means a module, an
/// enum or a trait, or as `path::{}`, which asks for the
/// same and brings `NOTHING`.
#[derive(Clone, PartialEq, Debug)]
pub struct Import { pub name: Box<str>, pub at: (u32, u32), pub path: Box<str>, pub itself: bool }

/// Read what follows `use`, up to the `;`. Gives None after an error.
pub fn import(lx: &mut Lexer, diags: &mut Vec<Diag>) -> Option<Vec<Import>> {
    let mut found = vec![];
    // `::name` is only the name of a crate, and the library is the only one.
    let of_crate = lx.tok == T::PathSep;
    if of_crate { lx.next() }
    tree(lx, diags, "", &mut found, 0)?;
    if lx.tok != T::Semi { diags.push(unexpected(lx, "`;`")); return None }
    lx.next();
    let mut list = vec![];
    for i in found {
        // Only the library has these names, so no path has to be followed to know what one of them means.
        if is_library(&i.name) { diags.push(only_the_library(&i.name, i.at)); continue }
        let mut i = i;
        if i.path.split("::").next() == Some("core") {
            let Some(rest) = i.path.strip_prefix("core::") else {
                diags.push(diag("unsupported", i.at.0, i.at.1, "`core` has not all that `std` has, so it cannot be brought in as a whole; write `std`".into()));
                continue;
            };
            if !in_core(rest) { diags.push(diag("unknown-path", i.at.0, i.at.1, format!("there is no `{}`; write `std::{rest}`", i.path))); continue }
            i.path = join("core", rest).into();
        }
        let Some(path) = Some(&*i.path).filter(|p| in_library(p)) else {
            if of_crate {
                let name = i.path.split("::").next().filter(|n| !n.is_empty()).unwrap_or("*");
                diags.push(diag("unknown-path", i.at.0, i.at.1, format!("after `::` must stand the name of a crate, and `{name}` is none")));
                return None;
            }
            list.push(i);
            continue;
        };
        if i.name.is_empty() {
            let before = list.len();
            list.extend(inside(path).into_iter().map(|n| Import { name: n.into(), at: i.at, path: join(path, n).into(), itself: false }));
            if list.len() > before { continue }
        } else if exists(path) && !(i.itself && !holds(path)) { list.push(i); continue }
        if i.itself && exists(path) { diags.push(diag("unknown-path", i.at.0, i.at.1, not_itself(path))); return None }
        diags.push(match crate::rust_names::lacking(path) {
            Some(m) => diag("unsupported", i.at.0, i.at.1, m.into()),
            None => diag("unknown-path", i.at.0, i.at.1, format!("there is no `{path}` in the library of Rust")),
        });
        return None;
    }
    Some(list)
}
/// The same in a file without modules, where all names stand together.
pub fn at_root(list: &mut [Import], diags: &mut Vec<Diag>) {
    for i in list {
        if let Some(rest) = i.path.strip_prefix("crate::").or_else(|| i.path.strip_prefix("self::")) { i.path = rest.into() }
        if i.path.starts_with("super") { diags.push(diag("unknown-path", i.at.0, i.at.1, "there is no module around this, so there is no `super`".into())) }
        if matches!(&*i.name, "_" | NOTHING) { i.name = nameless(&i.path).into() }
    }
}
/// Any number of traits can be brought in without a name: one that no program can write, and that does
/// not look like the name of something in an `impl`.
pub fn nameless(path: &str) -> String { format!("_ {}", path.replace("::", " ")) }
/// Does this name always mean the library?
pub fn is_library(name: &str) -> bool { matches!(name, "std" | "core") }
pub fn only_the_library(name: &str, at: (u32, u32)) -> Diag {
    diag("unsupported", at.0, at.1, format!("`{name}` always means the library of Rust in Pon, everywhere without a `use`: nothing else can have this name, and no `use` can bring it in"))
}
/// Is what `std` has at this path in `core` too?
pub fn in_core(path: &str) -> bool {
    let (module, rest) = cut(path).unwrap_or((path, ""));
    let name = cut(rest).map_or(rest, |r| r.0);
    match module {
        "borrow" => !matches!(name, "Cow" | "ToOwned"), "fmt" => name != "format", "hash" => !matches!(name, "DefaultHasher" | "RandomState"), "sync" => name == "atomic", "time" => !matches!(name, "Instant" | "SystemTime" | "SystemTimeError" | "UNIX_EPOCH"),
        "net" => !matches!(name, "Incoming" | "Shutdown" | "TcpListener" | "TcpStream" | "ToSocketAddrs" | "UdpSocket"), "ffi" => !name.starts_with("Os"),
        "boxed" | "collections" | "env" | "fs" | "io" | "os" | "path" | "process" | "rc" | "string" | "thread" | "vec" => false,
        _ => true,
    }
}
/// Does this path begin with the library?
pub fn in_library(path: &str) -> bool { cut(path).is_some_and(|p| is_library(p.0)) || path == "std" }
/// These modules of `core` lack something that those of `std` have, so a name for one of them goes on with `core`.
fn is_smaller(module: &str) -> bool { matches!(module, "borrow" | "fmt" | "hash" | "net" | "time") }
/// What stands at `name` in `of`. All that `core` has is called as in `std`, but for those modules themselves, and
/// what it lacks keeps a name that nothing has.
pub fn join(of: &str, name: &str) -> String {
    let path = format!("{of}::{name}");
    match path.strip_prefix("core::") { Some(rest) if in_core(rest) && !is_smaller(rest) => format!("std::{rest}"), _ => path }
}
/// The same for a whole path, of those modules too.
fn as_std(path: &str) -> Cow<'_, str> { path.strip_prefix("core::").filter(|r| in_core(r)).map_or(path.into(), |r| format!("std::{r}").into()) }
fn tree(lx: &mut Lexer, diags: &mut Vec<Diag>, before: &str, out: &mut Vec<Import>, nest: u32) -> Option<()> {
    let mut path = before.to_string();
    if nest > 20 { diags.push(diag("too-deep", lx.start, lx.end, "this is nested too deeply".into())); return None }
    loop {
        let at = (lx.start, lx.end);
        match lx.tok {
            T::LBrace => {
                lx.next();
                // The path must lead to something even then.
                if lx.tok == T::RBrace && !matches!(&*path, "" | "crate" | "self") { out.push(Import { name: NOTHING.into(), at, path: path.as_str().into(), itself: true }) }
                while lx.tok != T::RBrace {
                    tree(lx, diags, &path, out, nest + 1)?;
                    if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RBrace { diags.push(unexpected(lx, "`,` or `}`")); return None }
                }
                lx.next();
                return Some(());
            }
            T::Star => { lx.next(); out.push(Import { name: "".into(), at, path: path.into(), itself: false }); return Some(()) }
            _ => {}
        }
        let word = String::from_utf8_lossy(&lx.src[at.0 as usize..at.1 as usize]).into_owned();
        if !(lx.tok == T::Ident || lx.tok == T::SelfValue || matches!(&*word, "crate" | "super")) || word.starts_with("r#") { diags.push(unexpected(lx, "a name")); return None }
        lx.next();
        // `{self, Name}` means the module itself.
        let itself = word == "self" && !path.is_empty();
        if path.is_empty() && matches!(&*word, "crate" | "self" | "super") && lx.tok != T::PathSep { diags.push(unexpected(lx, "`::`")); return None }
        if matches!(&*word, "crate" | "super") && !(path.is_empty() || word == "super" && (path.ends_with("super") || path == "self")) { diags.push(diag("syntax", at.0, at.1, format!("`{word}` can only stand at the beginning of a path"))); return None }
        // In a block, it matters whether a path begins in the module around that.
        if !itself {
            if !path.is_empty() { path += "::" }
            path += &word;
        }
        if lx.tok == T::PathSep && !itself { lx.next(); continue }
        let (mut name, mut at) = (crate::written::last(&path).to_string(), at);
        if lx.tok == T::As {
            lx.next();
            at = (lx.start, lx.end);
            if !matches!(lx.tok, T::Ident | T::Underscore) { diags.push(unexpected(lx, "a name")); return None }
            name = String::from_utf8_lossy(&lx.src[at.0 as usize..at.1 as usize]).into_owned();
            lx.next();
        } else if matches!(&*name, "crate" | "self" | "super") { diags.push(diag("syntax", at.0, at.1, format!("this needs a name; write `self as name`"))); return None }
        out.push(Import { name: name.into(), at, path: path.into(), itself });
        return Some(());
    }
}

impl Sigs {
    /// What `use` makes of the first name in a path.
    pub(crate) fn alias(&self, name: &str) -> Option<(pon_ir::SymId, &str)> {
        if !self.has_uses() { return None }
        match self.lookup(name) { Some((sym, Sig::Use(path))) => Some((sym, path)), _ => None }
    }
    /// The paths of all that the file uses.
    pub(crate) fn uses(&self) -> impl Iterator<Item = (pon_ir::SymId, &str)> {
        self.imports.iter().map(|&sym| match self.own(sym) { Some(Sig::Use(path)) => (sym, &**path), _ => unreachable!() })
    }
    /// A path with everything that `use` leaves out: it begins with `std` or something of the file. `used` is
    /// told what is looked at. In a file with modules, all names that come here are whole already.
    pub(crate) fn real<'n>(&self, name: &'n str, mut used: impl FnMut(pon_ir::SymId)) -> Cow<'n, str> {
        if self.modules().is_some() { return plain(name).into() }
        let mut path = Cow::Borrowed(name);
        for _ in 0..8 {
            let (first, rest) = path.split_once("::").map_or((&*path, None), |(a, b)| (a, Some(b)));
            let next = match (first, rest) {
                ("crate" | "self", Some(rest)) => rest.to_string(),
                ("core", Some(rest)) if in_core(rest) => format!("std::{rest}"),
                ("core", Some(_)) => return path,
                ("std", _) => {
                    let short = plain(&path);
                    return if short.len() == path.len() { path } else { short.to_string().into() };
                }
                _ => {
                    let Some((sym, to)) = self.alias(first) else { return path };
                    used(sym);
                    match rest { Some(rest) => format!("{to}::{rest}"), None => to.to_string() }
                }
            };
            path = next.into();
        }
        path
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn imports_follow_edits_in_symbol_order() {
        let mut sigs = super::Sigs::default();
        let (a, b) = (sigs.intern("a"), sigs.intern("b"));
        sigs.set(b, Some(super::Sig::Use("second".into())));
        sigs.set(a, Some(super::Sig::Use("first".into())));
        assert_eq!(sigs.uses().collect::<Vec<_>>(), [(a, "first"), (b, "second")]);
        sigs.set(a, None);
        sigs.set(b, Some(super::Sig::Use("changed".into())));
        assert_eq!(sigs.uses().collect::<Vec<_>>(), [(b, "changed")]);
        sigs.set(b, None);
        assert!(!sigs.has_uses());
    }
    #[test]
    fn everything_named_is_there() {
        crate::instance::load_net();
        for (m, n, flat) in super::all() { assert!(flat.is_empty() || crate::instance::std_item(flat).is_some(), "{m}::{n}") }
        // Nothing is both a module and a name, and what no one has is not found.
        for (m, n, flat) in super::all() {
            let path = format!("{m}::{n}");
            assert_eq!(super::find(&path), Some(flat), "{path}");
            assert!(!super::is_module(&path), "{path}");
            for other in [format!("{path}x"), format!("{path} "), format!("{m}::"), format!("{m}{n}"), format!("{path} Eq"), format!("{m}::{}", &n[..n.len() - 1])] {
                assert_eq!(super::find(&other), super::all().find(|(m, n, _)| other == format!("{m}::{n}")).map(|f| f.2), "{other}");
            }
        }
        assert_eq!(super::find("std::cmp::Ordering Reverse"), None);
        for n in super::PRELUDE { assert!(crate::instance::std_item(n).is_some(), "{n}") }
    }
}
