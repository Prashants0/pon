// Silent wrong error representation: File::set_len(len) for len > i64::MAX (sys_darwin.tovi sys_truncate)
// casts len as i64 and passes a negative off_t to ftruncate(2), yielding raw_os_error() == Some(22)
// instead of None as in rustc --edition 2024 (debug and -O), which rejects overflow before the syscall.
use std::env;
use std::fs::{self, File};
use std::path::PathBuf;

fn main() {
    let base = PathBuf::from(env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string()))
        .join("tovi_found_xa06_set_len");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let f = File::create(base.join("f.bin")).unwrap();
    let e1 = f.set_len((i64::MAX as u64) + 1).unwrap_err();
    let e2 = f.set_len(u64::MAX).unwrap_err();
    println!("e1=({:?}, {:?}) e2=({:?}, {:?})", e1.kind(), e1.raw_os_error(), e2.kind(), e2.raw_os_error());
    drop(f);
    let _ = fs::remove_dir_all(&base);
}
