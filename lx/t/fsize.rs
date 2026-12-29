use std::io::Write;
fn main() { let mut f = std::fs::File::create("f").unwrap(); let r = f.write_all(&[1u8; 20000]); println!("{r:?}"); println!("{:?}", std::fs::copy("/usr/bin/env", "g")); println!("{:?}", std::fs::metadata("f").map(|m| m.len())); }
