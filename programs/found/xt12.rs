// small: text of a panic; also in tovi74 | crates/tovi_front/src/fs.tovi:404 set_extension
// xs18 repaired add_extension only. Rust has one function (validate_extension) for set_extension, with_extension and add_extension, which names the text: `extension cannot contain path separators: "x/y"`. Repair: the same function for both.
// rustc: | extension cannot contain path separators: "x/y"
// Tovi 135b11480: | extension cannot contain path separators
fn main() { let mut p = std::path::PathBuf::from("a.b"); p.set_extension("x/y"); }
