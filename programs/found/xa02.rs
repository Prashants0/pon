// Silent wrong result / I/O failure on >2 GiB buffers: sys_read and sys_write (sys_darwin.tovi)
// pass buf.len() directly to Darwin read(2)/write(2) without clamping to i32::MAX (2_147_483_647).
// macOS returns EINVAL for counts > INT_MAX; rustc --edition 2024 (debug and -O) clamps and returns
// Ok(0) on /dev/null read and Ok(2147483647) on /dev/null write, while Tovi returns Err(InvalidInput, Some(22)).
use std::fs::OpenOptions;
use std::io::{Read, Write};

fn main() {
    let mut buf = vec![0u8; 2_147_483_648usize + 4096];
    let mut f = OpenOptions::new().read(true).write(true).open("/dev/null").unwrap();
    let r = f.read(&mut buf).map_err(|e| (e.kind(), e.raw_os_error()));
    let w = f.write(&buf).map_err(|e| (e.kind(), e.raw_os_error()));
    println!("read={:?} write={:?}", r, w);
}
