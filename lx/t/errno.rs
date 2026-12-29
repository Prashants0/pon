use std::io::Error;
fn main() { for c in -2..140 { let e = Error::from_raw_os_error(c); println!("{c} {:?} | {e} | {e:?} | {}", e.kind(), e.kind()); } for c in [512, 4095, i32::MAX, i32::MIN] { println!("{:?}", Error::from_raw_os_error(c)); } }
