// Silent wrong result & destructive deletion: fs::remove_dir_all on paths ending in `.` or `..`
// deletes the resolved directory and returns Ok(()) in Tovi (sys_darwin.tovi sys_remove_tree calls
// Darwin removefile(..., REMOVEFILE_RECURSIVE)), whereas rustc --edition 2024 (debug and -O)
// returns Err(InvalidInput, Some(22)) for `a/.` and preserves `a` (and preserves `sandbox` for
// `sandbox/inner/..`). Calling remove_dir_all(".") in Tovi deletes the current working directory.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let base = PathBuf::from(env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string()))
        .join("tovi_found_xa01_rm_dots");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let a = base.join("a");
    fs::create_dir(&a).unwrap();
    fs::write(a.join("keep.txt"), "precious").unwrap();
    let r1 = fs::remove_dir_all(a.join("."));
    println!("a/. => {:?} a_exists={}", r1.map_err(|e| (e.kind(), e.raw_os_error())), a.exists());

    let sb = base.join("sandbox");
    fs::create_dir_all(sb.join("inner")).unwrap();
    fs::write(sb.join("keep.txt"), "safe").unwrap();
    let r2 = fs::remove_dir_all(sb.join("inner").join(".."));
    println!("inner/.. => {:?} sandbox_exists={}", r2.map_err(|e| (e.kind(), e.raw_os_error())), sb.exists());

    let _ = fs::remove_dir_all(&base);
}
