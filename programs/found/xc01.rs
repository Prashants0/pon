// Fault (High): two `&Path` or two `&OsStr` inside something else (Option, tuple, array, Vec, a struct or enum with a
// derive, the keys of a map or set) are compared by their LENGTH only. `p.extension() == Some(OsStr::new("zz"))` is
// true for "x.rs"; a BTreeMap<&OsStr, _> puts "c", "a" and "b" into one entry. Their hash is not that of Path either:
// a HashMap<&Path, _> does not find "a" under "a/". Compared alone, `Path::new("a") == Path::new("b")` is right.
// Place: crates/tovi_front/src/lower/own.rs:577 (equal), crates/tovi_front/src/lower/known.rs:76 (hash_value) and :189
// (order): a wide reference is taken for a slice; Path and OsStr have no element type, so UNIT is compared `len` times.
// The implementation of the type itself must be asked (ask_trait with both words).
// How to see it: tovi build xc01.rs -o p && ./p     (1436bf0d and ae306dd6, debug and --release)
// expected (rustc): false false false / {"a": 1, "b": 1, "c": 1} / {"a": 2, "b": 1} / Some(1) / true
// got:              true true true / {"c": 3} / {"b": 2, "a/": 1} / None / false
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::Path;
#[derive(PartialEq)]
struct Job<'a> { file: &'a Path }
fn main() {
    let p = Path::new("x.rs");
    println!("{} {} {}", p.extension() == Some(OsStr::new("zz")), (Path::new("a"), 1) == (Path::new("b"), 1),
        Job { file: Path::new("a") } == Job { file: Path::new("b") });
    let mut m: BTreeMap<&OsStr, i32> = BTreeMap::new();
    for s in ["c", "a", "b"] { *m.entry(OsStr::new(s)).or_insert(0) += 1; }
    println!("{m:?}");
    let mut m: BTreeMap<&Path, i32> = BTreeMap::new();
    for s in ["b", "a", "a/"] { *m.entry(Path::new(s)).or_insert(0) += 1; }
    println!("{m:?}");
    let mut h: HashMap<&Path, i32> = HashMap::new();
    h.insert(Path::new("a/"), 1);
    println!("{:?}", h.get(Path::new("a")));
    println!("{}", vec![Path::new("a")] == vec![Path::new("a/")]);
}
