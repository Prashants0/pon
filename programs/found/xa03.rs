// Wrong accept: Tovi accepts unsized std::path::Path and std::ffi::OsStr in value positions
// (parameters, struct fields, Option, Vec, tuples, arrays, closures) in both debug and --release,
// while properly rejecting str, [u8], and dyn Trait. Types::resolve (types.rs) resolves Type::Named
// without checking is_unsized. rustc --edition 2024 refuses with E0277.
use std::ffi::OsStr;
use std::path::Path;

struct Bad {
    p: Path,
    o: OsStr,
}
fn take_path(_p: Path) {}
fn take_os(_o: OsStr) {}

fn main() {
    let _o: Option<Path> = None;
    let _v: Vec<OsStr> = Vec::new();
    let _c = |_p: Path| {};
}
