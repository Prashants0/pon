//! What the library of Rust has. With it, something that Tovi does not have (yet) is told from
//! what does not exist, and no name of Rust is taken for a misspelling of another.
use std::borrow::Cow;

const NAMES: &str = include_str!("rust_names.txt");
/// The methods of traits that nearly every type has.
const OF_ALL: [&str; 6] = ["borrow", "borrow_mut", "clone_into", "to_owned", "try_into", "type_id"];

fn of(owner: &str) -> Option<&'static str> { NAMES.lines().find_map(|l| l.strip_prefix(owner)?.strip_prefix(' ')) }
/// Has a type this method or function? `owner`: what `Checker::kind_names` calls the type, or a trait.
pub fn method(owner: &str, name: &str) -> bool {
    let is_int = |sign| owner.strip_prefix(sign).is_some_and(|n| n == "size" || n.parse::<u8>().is_ok());
    let owner = if is_int('i') { "int" } else if owner != "u8" && is_int('u') { "uint" } else { owner };
    of(owner).is_some_and(|l| l.split(' ').any(|n| n == name))
}
pub fn of_all(name: &str) -> bool { OF_ALL.contains(&name) }
/// Is there a module or something in one with this path?
fn exists(path: &str) -> bool { path.starts_with("std") && (of(path).is_some() || path.rsplit_once("::").is_some_and(|(of, name)| method(of, name))) }

/// Help text for a known Rust standard-library path that Tovi does not provide.
#[cold]
fn lacking_help(path: &str) -> Option<&'static str> {
    Some(match path {
        "std::sync::Arc" => "Tovi is single-threaded, so use `std::rc::Rc` instead",
        "std::sync::Mutex" | "std::sync::RwLock" | "std::sync::MutexGuard" | "std::sync::RwLockReadGuard" | "std::sync::RwLockWriteGuard" => {
            "Tovi is single-threaded, so use `std::cell::RefCell` (or `std::cell::Cell` for `Copy` types) instead"
        }
        "std::sync::OnceLock" | "std::sync::LazyLock" => {
            "Tovi is single-threaded, so use `std::cell::OnceCell` or `std::cell::LazyCell` instead"
        }
        p if p.starts_with("std::thread::") || p.starts_with("std::sync::mpsc") || matches!(p, "std::sync::Barrier" | "std::sync::Condvar" | "std::sync::Once") => {
            "Tovi is single-threaded (only `std::thread::sleep` is supported), so run the work sequentially instead"
        }
        p if p == "std::future" || p.starts_with("std::future::") || p == "std::task" || p.starts_with("std::task::") => {
            "Tovi has no async runtime, so write ordinary synchronous functions instead"
        }
        "std::mem::ManuallyDrop" | "std::mem::MaybeUninit" | "std::mem::transmute" | "std::mem::transmute_copy" | "std::mem::zeroed" | "std::cell::UnsafeCell" => {
            "low-level memory operations are not supported, so there is no replacement"
        }
        p if p.starts_with("std::ptr::") => {
            "raw pointer operations are not supported (only `std::ptr::eq` is), so use references or `Option` instead"
        }
        "std::fmt::Pointer" => "addresses are not shown, so there is no replacement",
        p if p == "std::pin" || p.starts_with("std::pin::") => "Tovi has no `Pin`, so there is no replacement",
        "std::ffi::CStr" | "std::ffi::CString" => "Tovi has no C FFI; use `&[u8]` or `String` instead",
        "std::panic" => {
            "catching panics and panic hooks are not supported; return a `Result` from the work instead of catching its panic, and leave out `set_hook`"
        }
        "std::panic::catch_unwind" | "std::panic::resume_unwind" | "std::panic::AssertUnwindSafe" | "std::panic::UnwindSafe" | "std::panic::RefUnwindSafe" => {
            "catching panics is not supported; return a `Result` or `Option` instead"
        }
        "std::panic::set_hook" | "std::panic::take_hook" | "std::panic::PanicHookInfo" => {
            "custom panic hooks are not supported; leave the call out: the text of a panic goes to stderr as usual"
        }
        "std::env::set_var" | "std::env::remove_var" => {
            "mutating process environment variables is unsafe in Rust 2024; pass overrides to child processes with `Command::env` instead"
        }
        _ => return None,
    })
}

/// Help text for a known Rust method that Tovi does not provide on `owner`.
#[cold]
pub fn method_help(owner: &str, name: &str) -> Option<&'static str> {
    Some(match name {
        "capacity" | "shrink_to_fit" | "shrink_to" => "it is about how memory is managed, so leave it out",
        "reserve_exact" => {
            if owner.starts_with("PathBuf") || owner.starts_with("OsString") {
                "leave it out"
            } else {
                "use `.reserve(..)` instead, or leave it out"
            }
        }
        "as_ptr" | "as_mut_ptr" | "as_ptr_range" | "as_mut_ptr_range" | "into_raw" | "from_raw" => {
            "raw pointers are not supported; use references or indices instead"
        }
        "get_unchecked" | "get_unchecked_mut" => "Tovi has no unsafe code; use `.get(..)` or indexing instead",
        "unwrap_unchecked" => "Tovi has no unsafe code; use `.unwrap()` instead",
        _ => return None,
    })
}

/// What to say of a name that Tovi does not know, if Rust knows it: a path, or a name without its module.
pub fn lacking(name: &str) -> Option<Cow<'static, str>> {
    if let Some(n) = name.strip_prefix("std::option::Option::").or_else(|| name.strip_prefix("std::result::Result::")).filter(|n| matches!(*n, "Some" | "None" | "Ok" | "Err")) {
        return Some(format!("`{n}` cannot be brought in by a `use`; it is known everywhere without").into())
    }
    if name.starts_with("std::") {
        const MACROS: [&str; 22] = ["assert", "assert_eq", "assert_ne", "cfg", "concat", "dbg", "debug_assert", "debug_assert_eq", "debug_assert_ne", "eprint", "eprintln", "format",
            "format_args", "matches", "print", "println", "stringify", "todo", "unimplemented", "unreachable", "write", "writeln"];
        if MACROS.contains(&&name[5..]) { return Some(format!("a `use` of `{name}!` is not supported; it is known everywhere without").into()) }
        // The name may be of something in it.
        let mut path = name;
        while !exists(path) { path = path.rsplit_once("::")?.0 }
        if path == "std" || crate::names::exists(path) { return None }
        return Some(match lacking_help(path) {
            Some(help) => format!("Tovi has no `{path}`; {help}").into(),
            None => format!("Tovi has no `{path}`").into(),
        });
    }
    if matches!(name, "f16" | "f128") { return Some(format!("type `{name}` is not supported; use f32 or f64").into()) }
    if !name.starts_with(|c: char| c.is_ascii_uppercase()) { return None }
    if crate::names::item_of(name).is_some() { return None }
    let module = NAMES.lines().filter(|l| l.starts_with("std")).find(|l| l.split(' ').skip(1).any(|n| n == name))?.split(' ').next()?;
    let full = format!("{module}::{name}");
    Some(match lacking_help(&full) {
        Some(help) => format!("Tovi has no `{name}` (in Rust `{full}`); {help}").into(),
        None => format!("Tovi has no `{name}` (in Rust `{full}`)").into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_rust_are_known() {
        assert!(method("Vec", "reserve") && method("[]", "rchunks") && method("i64", "abs") && method("u8", "is_ascii") && !method("u16", "abs") && !method("Vec", "lenght"));
        for n in ["std::sync::Arc", "std::thread::spawn", "std::sync::Mutex", "Mutex", "f16"] { assert!(lacking(n).is_some(), "{n}") }
        for n in ["std::thread", "std::time::Instant::now", "std::nothing::Rc", "std::rc::Rc", "std::vec::Vec", "Own", "std::collections::Foo"] { assert!(lacking(n).is_none(), "{n}") }
    }
}
