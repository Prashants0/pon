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
    ("std::clone", "Clone"),
    ("std::cmp", "Ordering Reverse PartialEq Eq PartialOrd Ord max min max_by min_by max_by_key min_by_key"),
    ("std::default", "Default"),
    ("std::f64::consts", "PI! TAU! E! SQRT_2! LN_2! LN_10! LOG2_E! LOG2_10! LOG10_E! LOG10_2! FRAC_PI_2! FRAC_PI_3! FRAC_PI_4! FRAC_PI_6! FRAC_PI_8! FRAC_1_PI! FRAC_2_PI! FRAC_1_SQRT_2! FRAC_2_SQRT_PI!"),
    ("std::f32::consts", "PI! TAU! E! SQRT_2! LN_2! LN_10! LOG2_E! LOG2_10! LOG10_E! LOG10_2! FRAC_PI_2! FRAC_PI_3! FRAC_PI_4! FRAC_PI_6! FRAC_PI_8! FRAC_1_PI! FRAC_2_PI! FRAC_1_SQRT_2! FRAC_2_SQRT_PI!"),
    ("std::char", "ToUppercase ToLowercase CharTryFromError TryFromCharError ParseCharError"),
    ("std::array", "IntoIter=ArrayIter from_fn=from_fn_array TryFromSliceError"),
    ("std::borrow", "Borrow"),
    ("std::collections", "BTreeMap BTreeSet HashMap HashSet BinaryHeap VecDeque"),
    ("std::boxed", "Box"),
    ("std::collections::vec_deque", "VecDeque Iter=DequeIter IterMut=DequeIterMut IntoIter=DequeIntoIter Drain=DequeDrain"),
    ("std::collections::binary_heap", "BinaryHeap PeekMut"),
    ("std::collections::btree_map", "BTreeMap Entry=BTreeEntry VacantEntry=BTreeVacant OccupiedEntry=BTreeOccupied Iter=BTreeIter IterMut=BTreeIterMut IntoIter=BTreeIntoIter Keys=BTreeKeys Values=BTreeValues ValuesMut=BTreeValuesMut IntoKeys=BTreeIntoKeys IntoValues=BTreeIntoValues Range=BTreeRange RangeMut=BTreeRangeMut"),
    ("std::collections::btree_set", "BTreeSet Iter=BTreeSetIter IntoIter=BTreeSetIntoIter Range=BTreeSetRange Union=BTreeUnion Intersection=BTreeIntersection Difference=BTreeDifference SymmetricDifference=BTreeSymmetricDifference"),
    ("std::collections::hash_map", "HashMap DefaultHasher Entry=HashEntry VacantEntry=HashVacant OccupiedEntry=HashOccupied Iter=HashIter IterMut=HashIterMut IntoIter=HashIntoIter Keys=HashKeys Values=HashValues ValuesMut=HashValuesMut IntoKeys=HashIntoKeys IntoValues=HashIntoValues Drain=HashDrain"),
    ("std::collections::hash_set", "HashSet Iter=HashSetIter IntoIter=HashSetIntoIter Drain=HashSetDrain Union=HashUnion Intersection=HashIntersection Difference=HashDifference SymmetricDifference=HashSymmetricDifference"),
    ("std::convert", "AsRef From Into TryFrom TryInto Infallible identity"),
    ("std::env", "args Args args_os ArgsOs var VarError vars Vars vars_os VarsOs var_os current_dir set_current_dir current_exe temp_dir"),
    ("std::error", "Error"),
    ("std::fmt", "Debug Display Write=FmtWrite Formatter Arguments Result=FmtResult Error=FmtError Alignment DebugStruct DebugTuple DebugList DebugSet DebugMap"),
    ("std::fs", "File OpenOptions Metadata FileType ReadDir DirEntry read=fs_read read_to_string=fs_string write=fs_write create_dir create_dir_all remove_file remove_dir remove_dir_all rename copy=fs_copy metadata symlink_metadata read_dir"),
    ("std::path", "Path PathBuf Display=PathDisplay"),
    ("std::ffi", "OsStr OsString"),
    ("std::time", "Instant Duration SystemTime SystemTimeError TryFromFloatSecsError UNIX_EPOCH"),
    ("std::thread", "sleep"),
    ("std::hash", "Hash Hasher DefaultHasher"),
    ("std::io", "stdin stdout stderr Stderr StderrLock empty=io_empty Empty=IoEmpty repeat=io_repeat Repeat=IoRepeat copy=io_copy sink=io_sink Sink Bytes=IoBytes Split=IoSplit Take=IoTake Chain=IoChain Stdin Stdout StdinLock StdoutLock Lines=IoLines Read BufRead Write=IoWrite BufWriter BufReader Cursor IntoInnerError ErrorKind Error=IoError Result=IoResult read_to_string"),
    ("std::iter", "Iterator IntoIterator DoubleEndedIterator ExactSizeIterator Extend FromIterator Sum Product Map Filter FilterMap Inspect Enumerate Zip Chain Rev Take Skip StepBy TakeWhile SkipWhile MapWhile Scan FlatMap Flatten Peekable Fuse Cycle Copied Cloned Once Empty Repeat RepeatWith RepeatN OnceWith FromFn Successors repeat_n once_with once empty repeat repeat_with from_fn successors zip"),
    ("std::marker", "Copy Sized Send Sync PhantomData"),
    ("std::mem", "drop swap=mem_swap replace=mem_replace take=mem_take"),
    ("std::num", "TryFromIntError ParseIntError ParseFloatError"),
    ("std::option", "Option!"),
    ("std::ops", "Add Sub Mul Div Rem BitAnd BitOr BitXor Shl Shr Neg Not AddAssign SubAssign MulAssign DivAssign RemAssign BitAndAssign BitOrAssign BitXorAssign ShlAssign ShrAssign Fn FnMut FnOnce Range RangeInclusive RangeFrom RangeTo RangeToInclusive RangeFull RangeBounds Bound Index IndexMut Deref DerefMut Drop"),
    ("std::process", "exit! abort! ExitCode ExitStatus Command Stdio Output Child ChildStdin ChildStdout ChildStderr id=process_id"),
    ("std::ptr", "eq=ptr_eq"),
    ("std::rc", "Rc Weak"),
    ("std::cell", "Cell RefCell Ref RefMut BorrowError BorrowMutError"),
    ("std::result", "Result!"),
    ("std::slice", "Iter IterMut Windows Chunks ChunksMut RChunks ChunkBy"),
    ("std::str", "FromStr from_utf8 Utf8Error ParseBoolError Chars CharIndices Bytes Lines Split SplitN SplitWhitespace MatchIndices Matches"),
    ("std::string", "String! FromUtf8Error ToString Drain=DrainText"),
    ("std::vec", "Vec! IntoIter Drain"),
    ("std::sync::atomic", "Ordering=AtomicOrdering AtomicBool AtomicU8 AtomicU16 AtomicU32 AtomicU64 AtomicUsize AtomicI8 AtomicI16 AtomicI32 AtomicI64 AtomicIsize fence compiler_fence"),
];
/// The types whose names mean themselves everywhere, with their modules.
const PLAIN: [&str; 4] = ["std::option::Option", "std::result::Result", "std::string::String", "std::vec::Vec"];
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
prelude!("Box", "Clone", "Copy", "Sized", "Send", "Sync", "PartialEq", "Eq", "PartialOrd", "Ord", "Default", "Fn", "FnMut", "FnOnce", "ToString", "Iterator", "IntoIterator", "DoubleEndedIterator", "ExactSizeIterator", "Extend", "FromIterator", "From", "Into", "AsRef", "TryFrom", "TryInto", "Drop", "drop");

fn all() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> { MODULES.iter().flat_map(of_module) }
fn of_module((module, names): &'static (&'static str, &'static str)) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    names.split(' ').map(|n| {
        let (name, flat) = n.split_once('=').unwrap_or_else(|| n.strip_suffix('!').map_or((n, n), |n| (n, "")));
        (*module, name, flat)
    })
}
/// What the name with this path is called in `std.pon`, or "" if the compiler does it.
pub fn find(path: &str) -> Option<&'static str> {
    let (module, name) = path.rsplit_once("::")?;
    of_module(MODULES.iter().find(|m| m.0 == module)?).find(|f| f.1 == name).map(|f| f.2)
}
/// How something of `std.pon` is called in a message. If it has another name there, the module comes before it.
pub fn shown(name: &str) -> Cow<'_, str> {
    static RENAMED: std::sync::OnceLock<Vec<(&str, &str, &str)>> = std::sync::OnceLock::new();
    let renamed = RENAMED.get_or_init(|| all().filter(|(_, n, flat)| n != flat && !flat.is_empty()).collect());
    let other = renamed.iter().find(|(_, _, flat)| *flat == name);
    other.map_or(name.into(), |(m, n, _)| format!("{}::{n}", crate::written::last(m)).into())
}
/// The same with its path.
pub fn whole(name: &str) -> Cow<'_, str> { all().find(|(_, _, flat)| *flat == name).map_or(name.into(), |(m, n, _)| format!("{m}::{n}").into()) }
/// The names that everything in a path of the library means.
pub fn inside(path: &str) -> Vec<&'static str> {
    if let Some(Sig::Struct(s)) = find(path).and_then(crate::instance::std_item).map(|f| f.1) { return s.variants.iter().flatten().map(|v| &*v.name).collect() }
    MODULES.iter().filter(|m| m.0 == path).flat_map(of_module).map(|(_, n, _)| n).collect()
}
/// Is there something in the library with this path?
pub fn exists(path: &str) -> bool { is_module(path) || find(path).is_some() || path.rsplit_once("::").is_some_and(|(of, name)| inside(of).contains(&name)) }
/// Is what has this path in the library known in this space? One that is not there counts as a type.
pub fn is_in(path: &str, space: Space) -> bool {
    let (is_type, name) = (space == Space::Type, crate::written::last(path));
    if is_module(path) { return is_type }
    let made = |form: crate::Form| is_type || form != crate::Form::Named;
    match find(path) {
        // Constants have no small letters, and functions no large ones.
        Some("") => is_type == (name.contains(|c: char| c.is_ascii_lowercase()) && name.contains(|c: char| c.is_ascii_uppercase())),
        Some(flat) => match crate::instance::std_item(flat) {
            Some((_, Sig::Fn(_) | Sig::Const(_))) => !is_type,
            Some((_, Sig::Struct(s))) if s.variants.is_none() => is_type || made(s.form) && !s.is_closed(),
            _ => is_type,
        },
        None => match path.rsplit_once("::").and_then(|p| find(p.0)).and_then(crate::instance::std_item) {
            Some((_, Sig::Struct(s))) if let Some(v) = s.variants.iter().flatten().find(|v| *v.name == *name) => made(v.form),
            _ => is_type,
        },
    }
}
pub fn is_module(path: &str) -> bool { MODULES.iter().any(|(m, _)| m.strip_prefix(path).is_some_and(|r| r.is_empty() || r.starts_with("::"))) }
/// The module of the library that has a path ending in this.
pub fn module_of(name: &str) -> Option<&'static str> { MODULES.iter().map(|m| m.0).find(|m| m.strip_suffix(name).is_some_and(|r| r.ends_with("::"))) }
/// The path of the first item of the library with this name.
pub fn item_of(name: &str) -> Option<String> { all().find(|(_, n, _)| *n == name).map(|(m, n, _)| format!("{m}::{n}")) }
/// Something that `use` brings in: the name there, where that stands, and the path. If that is
/// everything in the path, the name is empty.
#[derive(Clone, Debug)]
pub struct Import { pub name: Box<str>, pub at: (u32, u32), pub path: Box<str> }

/// Read what follows `use`, up to the `;`. Gives None after an error.
pub fn import(lx: &mut Lexer, diags: &mut Vec<Diag>) -> Option<Vec<Import>> {
    let mut found = vec![];
    if lx.tok == T::PathSep {
        lx.next();
        // It names a crate, whatever else has that name.
        let word = &lx.src[lx.start as usize..lx.end as usize];
        if !matches!(word, b"std" | b"core" | b"alloc") {
            diags.push(if lx.tok == T::Ident { diag("unknown-path", lx.start, lx.end, format!("there is no crate `{}`; a path that begins with `::` names one", String::from_utf8_lossy(word))) } else { unexpected(lx, "the name of a crate") });
            return None;
        }
    }
    tree(lx, diags, "", &mut found, 0)?;
    if lx.tok != T::Semi { diags.push(unexpected(lx, "`;`")); return None }
    lx.next();
    let mut list = vec![];
    for i in found {
        let Some(path) = i.path.strip_prefix("std").filter(|r| r.is_empty() || r.starts_with("::")).map(|_| &*i.path) else { list.push(i); continue };
        if i.name.is_empty() {
            let before = list.len();
            list.extend(inside(path).into_iter().map(|n| Import { name: n.into(), at: i.at, path: format!("{path}::{n}").into() }));
            if list.len() > before { continue }
        } else if exists(path) { list.push(i); continue }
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
        if &*i.name == "_" { i.name = nameless(&i.path).into() }
    }
}
/// Any number of traits can be brought in without a name: one that no program can write, and that does
/// not look like the name of something in an `impl`.
pub fn nameless(path: &str) -> String { format!("_ {}", path.replace("::", " ")) }
fn tree(lx: &mut Lexer, diags: &mut Vec<Diag>, before: &str, out: &mut Vec<Import>, nest: u32) -> Option<()> {
    let mut path = before.to_string();
    if nest > 20 { diags.push(diag("too-deep", lx.start, lx.end, "this is nested too deeply".into())); return None }
    loop {
        let at = (lx.start, lx.end);
        match lx.tok {
            T::LBrace => {
                lx.next();
                while lx.tok != T::RBrace {
                    tree(lx, diags, &path, out, nest + 1)?;
                    if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RBrace { diags.push(unexpected(lx, "`,` or `}`")); return None }
                }
                lx.next();
                return Some(());
            }
            T::Star => { lx.next(); out.push(Import { name: "".into(), at, path: path.into() }); return Some(()) }
            _ => {}
        }
        let word = String::from_utf8_lossy(&lx.src[at.0 as usize..at.1 as usize]).into_owned();
        if !(lx.tok == T::Ident || lx.tok == T::SelfValue || matches!(&*word, "crate" | "super")) || word.starts_with("r#") { diags.push(unexpected(lx, "a name")); return None }
        lx.next();
        // `{self, Name}` means the module itself.
        let itself = word == "self" && !path.is_empty();
        if path.is_empty() && matches!(&*word, "crate" | "self" | "super") && lx.tok != T::PathSep { diags.push(unexpected(lx, "`::`")); return None }
        if matches!(&*word, "crate" | "super") && !(path.is_empty() || word == "super" && path.ends_with("super")) { diags.push(diag("syntax", at.0, at.1, format!("`{word}` can only stand at the beginning of a path"))); return None }
        // In a block, it matters whether a path begins in the module around that.
        if !itself {
            if !path.is_empty() { path += "::" }
            path += if path.is_empty() && matches!(&*word, "core" | "alloc") { "std" } else { &word };
        }
        if lx.tok == T::PathSep && !itself { lx.next(); continue }
        let (mut name, mut at) = (crate::written::last(&path).to_string(), at);
        if lx.tok == T::As {
            lx.next();
            at = (lx.start, lx.end);
            if !matches!(lx.tok, T::Ident | T::Underscore) { diags.push(unexpected(lx, "a name")); return None }
            name = String::from_utf8_lossy(&lx.src[at.0 as usize..at.1 as usize]).into_owned();
            lx.next();
        }
        out.push(Import { name: name.into(), at, path: path.into() });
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
                ("core" | "alloc", Some(rest)) => format!("std::{rest}"),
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
        for (m, n, flat) in super::all() { assert!(flat.is_empty() || crate::instance::std_item(flat).is_some(), "{m}::{n}") }
        for n in super::PRELUDE { assert!(crate::instance::std_item(n).is_some(), "{n}") }
    }
}
