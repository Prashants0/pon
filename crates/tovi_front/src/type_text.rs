//! What a type is called: for `std::any::type_name` as rustc writes it, and for `TypeId` so that no two types have the same.
use crate::written::{Len, TraitRef};
use crate::{Prim, Sig, Sigs, Type, instance};
use tovi_ir::SymId;
use std::fmt::Write;

/// Where rustc has what the library declares. With `'` before it, it has a lifetime. `A=B`: `B` is its name in the library here.
const PATHS: &[(&str, &str)] = &[
    ("core::any", "Any TypeId"),
    ("alloc::borrow", "'Cow"),
    ("alloc::boxed", "Box"),
    ("alloc::collections", "TryReserveError"),
    ("alloc::collections::binary_heap", "BinaryHeap"),
    ("alloc::collections::btree::map", "BTreeMap"),
    ("alloc::collections::btree::set", "BTreeSet"),
    ("alloc::collections::linked_list", "LinkedList"),
    ("alloc::collections::vec_deque", "VecDeque"),
    ("alloc::io::buf_read", "BufRead"),
    ("alloc::io::buffered::bufreader", "BufReader"),
    ("alloc::io::buffered::bufwriter", "BufWriter"),
    ("alloc::io::buffered::linewriter", "LineWriter"),
    ("alloc::io::read", "Read"),
    ("alloc::rc", "Rc Weak"),
    ("alloc::string", "FromUtf16Error FromUtf8Error String ToString"),
    ("alloc::vec", "Vec"),
    ("alloc::vec::into_iter", "IntoIter"),
    ("core::array", "TryFromSliceError"),
    ("core::cell", "'Ref 'RefMut BorrowError BorrowMutError Cell RefCell"),
    ("core::cell::lazy", "LazyCell"),
    ("core::cell::once", "OnceCell"),
    ("core::char", "TryFromCharError"),
    ("core::char::convert", "CharTryFromError ParseCharError"),
    ("core::char::decode", "DecodeUtf16Error"),
    ("core::cmp", "Ordering Reverse"),
    ("core::error", "Error"),
    ("core::fmt", "'Arguments 'Formatter Alignment Debug Display Error=FmtError Write=FmtWrite"),
    ("core::hash", "BuildHasherDefault"),
    ("core::io::cursor", "Cursor"),
    ("core::io::error", "Error=IoError ErrorKind"),
    ("core::io::seek", "Seek SeekFrom"),
    ("core::io::util", "Empty=IoEmpty Sink"),
    ("core::io::write", "Write=IoWrite"),
    ("core::iter::traits::iterator", "Iterator"),
    ("core::marker", "PhantomData Send Sync"),
    ("core::mem", "Discriminant"),
    ("core::net::ip_addr", "IpAddr Ipv4Addr Ipv6Addr"),
    ("core::net::parser", "AddrParseError"),
    ("core::net::socket_addr", "SocketAddr SocketAddrV4 SocketAddrV6"),
    ("core::num", "FpCategory"),
    ("core::num::error", "IntErrorKind ParseIntError TryFromIntError"),
    ("core::num::float_parse", "ParseFloatError"),
    ("core::num::saturating", "Saturating"),
    ("core::num::wrapping", "Wrapping"),
    ("core::ops::control_flow", "ControlFlow"),
    ("core::ops::function", "Fn FnMut FnOnce"),
    ("core::ops::range", "Bound Range RangeFrom RangeFull RangeInclusive RangeTo RangeToInclusive"),
    ("core::option", "Option"),
    ("core::result", "Result"),
    ("core::slice::iter", "'Iter"),
    ("core::str::error", "ParseBoolError Utf8Error"),
    ("core::str::iter", "'Chars"),
    ("core::time", "Duration"),
    ("std::collections::hash::map", "HashMap"),
    ("std::collections::hash::set", "HashSet"),
    ("std::env", "Args VarError"),
    ("std::ffi::os_str", "OsStr OsString"),
    ("std::fs", "DirEntry File FileType Metadata OpenOptions Permissions ReadDir"),
    ("std::hash::random", "DefaultHasher RandomState"),
    ("std::io::stdio", "Stderr Stdin Stdout"),
    ("std::net::tcp", "TcpListener TcpStream"),
    ("std::net::udp", "UdpSocket"),
    ("std::path", "'Component Path PathBuf StripPrefixError"),
    ("std::process", "Child Command ExitCode ExitStatus Output Stdio"),
    ("std::time", "Instant SystemTime SystemTimeError"),
];

const CALLS: &str = "a function or trait whose references last for ever cannot be told here from one that takes any";
/// Why something has no name, or nothing that tells it from all others.
pub struct Nameless(pub String);
type Res = Result<(), Nameless>;

pub struct Names<'s> {
    pub sigs: &'s Sigs,
    /// For `TypeId`, not to be read.
    pub exact: bool,
    pub out: String,
    /// In what a function takes and gives, a reference has a lifetime of its own.
    calls: bool,
}

/// The name of a type for `type_name`.
pub fn shown(sigs: &Sigs, t: &Type) -> Result<String, Nameless> { let mut n = Names { sigs, exact: false, out: String::new(), calls: false }; n.of(t)?; Ok(n.out) }
/// A number that no other type has. It must be the same in whichever function it is asked for.
pub fn number(sigs: &Sigs, t: &Type) -> Result<u64, Nameless> {
    let mut n = Names { sigs, exact: true, out: String::new(), calls: false };
    n.of(t)?;
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in n.out.bytes() { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); }
    // Spread what the last ones say over all bits.
    h = (h ^ h >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93);
    Ok(h ^ h >> 32)
}

impl Names<'_> {
    fn list(&mut self, all: &[Type]) -> Res {
        for (i, t) in all.iter().enumerate() { if i > 0 { self.out += ", " } self.of(t)? }
        Ok(())
    }
    fn of(&mut self, t: &Type) -> Res {
        match t {
            Type::Prim(p) => self.out += if *p == Prim::Unit { "()" } else { crate::item::prim_name(*p as u32) },
            Type::Str => self.out += "str",
            Type::String => self.library("String", &[])?,
            Type::Vec(t) => self.library("Vec", std::slice::from_ref(t))?,
            Type::Option(t) => self.library("Option", std::slice::from_ref(t))?,
            Type::Result(b) => { self.library("Result", &[])?; self.out.push('<'); self.of(&b.0)?; self.out += ", "; self.of(&b.1)?; self.out.push('>') }
            Type::Fault(i) => self.library(crate::written::last(crate::types::FAULTS[*i as usize]), &[])?,
            Type::Tuple(parts) => { self.out.push('('); self.list(parts)?; self.out += if parts.len() == 1 { ",)" } else { ")" } }
            Type::Array(a) => { self.out.push('['); self.of(&a.0)?; self.out += "; "; self.number(&a.1)?; self.out.push(']') }
            Type::Slice(t) => { self.out.push('['); self.of(t)?; self.out.push(']') }
            Type::Ref(_, t) => { self.reference(""); self.of(t)? }
            Type::RefMut(_, t) => { self.reference("mut "); self.of(t)? }
            Type::Number(n) => self.number(n)?,
            Type::Named(name) => self.named(name, &[])?,
            Type::Of(of) => self.named(&of.name, &of.args)?,
            Type::Dyn(of) => {
                self.out += "dyn ";
                self.object(&of.0)?;
                for m in &of.2 { self.out += " + "; self.named(m, &[])? }
            }
            Type::Closure(i) if self.exact => self.closure(SymId(*i))?,
            Type::Closure(_) => return Err(Nameless("the name that Rust gives a closure is not known here".into())),
            // A function and a pointer to it are one type here, and two in Rust.
            Type::Pointer(_) => return Err(Nameless("a function and a pointer to one cannot be told apart here".into())),
            _ => return Err(Nameless("this type has no name here".into())),
        }
        Ok(())
    }
    fn reference(&mut self, of: &str) { self.out.push('&'); if self.calls { self.out += "'_ " } self.out += of }
    fn number(&mut self, n: &Len) -> Res {
        let Len::Value(n) = n else { return Err(Nameless("a number in this type is not known here".into())) };
        let _ = write!(self.out, "{n}");
        Ok(())
    }
    /// Something with this name in the library here.
    fn library(&mut self, name: &str, args: &[Type]) -> Res {
        let mut life = "";
        if name == "FnPointer" {
            // Which references are `'static` and which have lifetimes of their own is not said here, but both are types of their own in Rust.
            let ([params, ret, Type::Number(n)], outer) = (args, std::mem::take(&mut self.calls)) else { return Err(Nameless(CALLS.into())) };
            if !matches!(**n, Len::Value(0)) || self.may_borrow(params) || self.may_borrow(ret) { return Err(Nameless(CALLS.into())) }
            self.out += "fn(";
            match params { Type::Tuple(all) => self.list(all)?, Type::Prim(Prim::Unit) => {} one => self.of(one)? }
            self.out.push(')');
            if *ret != Type::Prim(Prim::Unit) { self.out += " -> "; self.of(ret)? }
            self.calls = outer;
            return Ok(());
        }
        if self.exact { self.out += "::"; self.out += name } else if let Some(of) = name.strip_prefix("NonZero").filter(|n| !n.is_empty()) {
            let _ = write!(self.out, "core::num::nonzero::NonZero<{}>", of.to_ascii_lowercase());
        } else {
            let found = PATHS.iter().find_map(|(path, names)| names.split(' ').find_map(|n| {
                let bare = n.trim_start_matches('\'');
                let (real, here) = bare.split_once('=').unwrap_or((bare, bare));
                (here == name).then_some((*path, real, bare.len() < n.len()))
            }));
            let Some((path, real, lives)) = found else { return Err(Nameless(format!("the path that Rust has for `{}` is not known here", crate::names::shown(name)))) };
            let _ = write!(self.out, "{path}::{real}");
            if lives { life = "'_" }
        }
        // The usual hasher of a map is not said.
        let args = match args { [rest @ .., Type::Named(h)] if !self.exact && matches!(name, "HashMap" | "HashSet") && &**h == "::RandomState" => rest, all => all };
        self.arguments(life, args)
    }
    fn arguments(&mut self, lives: &str, args: &[Type]) -> Res {
        if lives.is_empty() && args.is_empty() { return Ok(()) }
        self.out.push('<');
        self.out += lives;
        if !lives.is_empty() && !args.is_empty() { self.out += ", " }
        self.list(args)?;
        self.out.push('>');
        Ok(())
    }
    /// A declared type or trait. Those of the library have `::` before their name.
    fn named(&mut self, name: &str, args: &[Type]) -> Res {
        if let Some(name) = name.strip_prefix("::") { return self.library(name, args) }
        let Some((_, sig)) = self.sigs.look(name, false) else { return Err(Nameless(format!("nothing is known of `{name}` here"))) };
        let lives = match sig { Sig::Struct(s) => s.generics.as_ref().map_or(0, |g| g.lives.len()), _ => 0 };
        if self.exact { self.out += name } else {
            let within = self.sigs.modules().is_some_and(|m| m.inside.binary_search_by(|i| (*i.0).cmp(name)).is_ok());
            if within { return Err(Nameless(format!("`{}` is declared in a function, and the path that Rust gives it is not known here", crate::modules::short(name)))) }
            self.out += self.sigs.program();
            self.out += "::";
            self.out += &name.replace(crate::modules::SEP, "::");
        }
        let lives = if self.exact { String::new() } else { vec!["'_"; lives].join(", ") };
        self.arguments(&lives, args)
    }
    fn object(&mut self, of: &TraitRef) -> Res {
        let calls = of.is_call();
        // The same for `dyn for<'a> Trait<&'a T>`.
        if of.parts().any(|p| self.may_borrow(p)) || !calls && self.lives_of_trait(&of.name) { return Err(Nameless(CALLS.into())) }
        if !calls {
            let bare = self.out.len();
            self.named(&of.name, &of.args)?;
            if of.assoc.is_empty() { return Ok(()) }
            if self.out.ends_with('>') && !of.args.is_empty() { self.out.pop(); self.out += ", " } else { self.out.push('<') }
            debug_assert!(self.out.len() > bare);
            for (i, (name, t)) in of.assoc.iter().enumerate() { if i > 0 { self.out += ", " } self.out += name; self.out += " = "; self.of(t)? }
            self.out.push('>');
            return Ok(());
        }
        self.named(&of.name, &[])?;
        let before = std::mem::replace(&mut self.calls, true);
        self.out.push('(');
        match &of.args[..] { [Type::Tuple(all)] => self.list(all)?, [Type::Prim(Prim::Unit)] | [] => {} all => self.list(all)? }
        self.out.push(')');
        if let Some((_, t)) = of.assoc.first() && *t != Type::Prim(Prim::Unit) { self.out += " -> "; self.of(t)? }
        self.calls = before;
        Ok(())
    }
    fn may_borrow(&self, t: &Type) -> bool {
        let mut any = false;
        t.walk(&mut |t| any |= match t {
            Type::Ref(..) | Type::RefMut(..) | Type::Dyn(_) => true,
            Type::Named(n) => self.lives_of(n), Type::Of(o) => self.lives_of(&o.name),
            _ => false,
        });
        any
    }
    fn lives_of_trait(&self, name: &str) -> bool {
        let found = match name.strip_prefix("::") { Some(n) => instance::std_item(n), None => self.sigs.look(name, false) };
        !matches!(found, Some((_, Sig::Trait(t))) if t.around.gen_.lives.is_empty())
    }
    fn lives_of(&self, name: &str) -> bool {
        let found = match name.strip_prefix("::") { Some(n) => instance::std_item(n), None => self.sigs.look(name, false) };
        !matches!(found, Some((_, Sig::Struct(s))) if s.generics.as_ref().is_none_or(|g| g.lives.is_empty()))
    }
    fn closure(&mut self, sym: SymId) -> Res {
        let _ = match self.sigs.made_from(sym).as_deref() {
            Some(instance::Made::Closure(c)) => { self.closure(c.within)?; self.out += "{"; self.list(&c.fields)?; write!(self.out, "}}{}", c.number) }
            Some(instance::Made::Copy { of, args }) => { self.closure(*of)?; self.arguments("", args)?; Ok(()) }
            Some(_) => return Err(Nameless("this closure cannot be told from others here".into())),
            None => write!(self.out, "{}{}", if instance::is_std(sym) { "::" } else { "" }, self.sigs.name(sym)),
        };
        Ok(())
    }
}
