// Silent wrong result on Darwin: File::sync_all() calls fsync(2) (sys_darwin.tovi sys_sync)
// instead of Darwin fcntl(fd, F_FULLFSYNC). On /dev/null, rustc --edition 2024 (debug and -O)
// returns Err((Uncategorized, Some(19))) (ENODEV), whereas Tovi returns Ok(()).
use std::fs::File;

fn main() {
    let f = File::open("/dev/null").unwrap();
    println!("sync_all={:?}", f.sync_all().map_err(|e| (e.kind(), e.raw_os_error())));
}
