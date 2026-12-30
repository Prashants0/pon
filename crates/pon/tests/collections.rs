//! Long random sequences of operations on the collections of the library, which must do the same as
//! those of Rust: the programs in `collections/` print what every operation gives, as one number.
use std::path::Path;
use std::process::{Command, Output};

fn done(c: &mut Command) -> Output { let o = c.output().unwrap(); assert!(o.status.success(), "{c:?}\n{}", String::from_utf8_lossy(&o.stderr)); o }

fn same_as_rust(name: &str) {
    let dir = std::env::temp_dir().join(format!("pon-collections-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/collections/{name}.rs"));
    let mut all = vec![];
    if Command::new("rustc").arg("--version").output().is_ok() {
        let to = dir.join("rust");
        done(Command::new("rustc").args(["--edition", "2024", "-Awarnings", "-O", "-o"]).arg(&to).arg(&src));
        all.push(("rustc", done(&mut Command::new(to)).stdout));
    }
    let modes: &[(&str, Option<&str>)] = &[("pon", None), ("pon --release", Some("--release"))];
    for &(how, more) in modes {
        let to = dir.join(if more.is_some() { "release" } else { "debug" });
        done(Command::new(env!("CARGO_BIN_EXE_pon")).args(["build", "--no-daemon"]).args(more).arg(&src).arg("-o").arg(&to));
        all.push((how, done(&mut Command::new(to)).stdout));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(all[0].1.len() > 20, "{name} prints nothing");
    for (how, out) in &all[1..] {
        let (want, got) = (String::from_utf8_lossy(&all[0].1), String::from_utf8_lossy(out));
        for (a, b) in want.lines().zip(got.lines()) { assert_eq!(a, b, "{name}: {}, then {how}", all[0].0) }
        assert_eq!(want.lines().count(), got.lines().count(), "{name}: {how}");
    }
}

#[test]
fn btree_map() { same_as_rust("btree_map") }
#[test]
fn btree_set() { same_as_rust("btree_set") }
#[test]
fn hash_map() { same_as_rust("hash_map") }
#[test]
fn binary_heap() { same_as_rust("binary_heap") }
#[test]
fn vec_deque() { same_as_rust("vec_deque") }
#[test]
fn boxes() { same_as_rust("boxes") }
#[test]
fn lists() { same_as_rust("lists") }
#[test]
fn sorting() { same_as_rust("sorting") }
#[test]
fn text_behind() { same_as_rust("text_behind") }
#[test]
fn boxed_lists() { same_as_rust("boxed_lists") }
#[test]
fn shared() { same_as_rust("shared") }
#[test]
fn cells() { same_as_rust("cells") }
#[test]
fn cell_drops() { same_as_rust("cell_drops") }
#[test]
fn asks() { same_as_rust("asks") }
#[test]
fn bytes() { same_as_rust("bytes") }
#[test]
fn calls() { same_as_rust("calls") }
#[test]
fn flat() { same_as_rust("flat") }
#[test]
fn room() { same_as_rust("room") }
#[test]
fn names() { same_as_rust("names") }
#[test]
fn back() { same_as_rust("back") }
#[test]
fn captures() { same_as_rust("captures") }
#[test]
fn moved_parts() { same_as_rust("moved_parts") }
#[test]
fn moved_forms() { same_as_rust("moved_forms") }
#[test]
fn moved_layout() { same_as_rust("moved_layout") }
#[test]
fn moved_arrays() { same_as_rust("moved_arrays") }
#[test]
fn late_panics() { same_as_rust("late_panics") }
#[test]
fn local_keys() { same_as_rust("local_keys") }
#[test]
fn unwraps() { same_as_rust("unwraps") }
#[test]
fn matches() { same_as_rust("matches") }
