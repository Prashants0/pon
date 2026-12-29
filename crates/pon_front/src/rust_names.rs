//! What the library of Rust has. With it, something that Pon does not have (yet) is told from
//! what does not exist, and no name of Rust is taken for a misspelling of another.
use std::borrow::Cow;

const NAMES: &str = include_str!("rust_names.txt");
/// The methods of traits that nearly every type has.
const OF_ALL: [&str; 7] = ["borrow", "borrow_mut", "clone_from", "clone_into", "to_owned", "try_into", "type_id"];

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

/// What to say of a name that Pon does not know, if Rust knows it: a path, or a name without its module.
pub fn lacking(name: &str) -> Option<Cow<'static, str>> {
    if name.starts_with("std::") {
        // The name may be of something in it.
        let mut path = name;
        while !exists(path) { path = path.rsplit_once("::")?.0 }
        return (path != "std" && !crate::names::exists(path)).then(|| format!("Pon has no `{path}`").into())
    }
    if matches!(name, "f16" | "f128") { return Some(format!("type `{name}` is not supported").into()) }
    if matches!(name, "size_of" | "size_of_val" | "align_of" | "align_of_val") { return Some(format!("Pon has no `std::mem::{name}`").into()) }
    if !name.starts_with(|c: char| c.is_ascii_uppercase()) { return None }
    if crate::names::item_of(name).is_some() { return None }
    let module = NAMES.lines().filter(|l| l.starts_with("std")).find(|l| l.split(' ').skip(1).any(|n| n == name))?.split(' ').next()?;
    Some(format!("Pon has no `{name}` (in Rust `{module}::{name}`)").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_rust_are_known() {
        assert!(method("Vec", "reserve") && method("[]", "rchunks") && method("i64", "abs") && method("u8", "is_ascii") && !method("u16", "abs") && !method("Vec", "lenght"));
        for n in ["std::sync::Arc", "std::thread::spawn", "std::net::TcpStream", "Mutex", "f16"] { assert!(lacking(n).is_some(), "{n}") }
        for n in ["std::thread", "std::time::Instant::now", "std::nothing::Rc", "std::rc::Rc", "std::vec::Vec", "Own", "std::collections::Foo"] { assert!(lacking(n).is_none(), "{n}") }
    }
}
