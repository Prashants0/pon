// The numbers of errors of the system, and what they mean there.
use std::io::Error;

fn main() {
    for code in (0..16000).chain([-1, i32::MIN, i32::MAX, 0x1000_0005, 0x1000_0022, -0x3FFF_FFFB, -0x2FFF_FFFB]) {
        let e = Error::from_raw_os_error(code);
        println!("{} {:?} {}", code, e.kind(), e);
    }
    println!("{:?}", Error::from_raw_os_error(2));
    println!("{:?}", Error::from_raw_os_error(5).raw_os_error());
}
