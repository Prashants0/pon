use std::io::{self, Read, Write};
fn main() {
    // reading on after the end of a file that grows
    let p = std::env::args().nth(1).unwrap(); let mut s = String::new(); let mut n = io::stdin().read_line(&mut s).unwrap(); println!("{n} {s:?}"); s.clear(); n = io::stdin().read_line(&mut s).unwrap(); println!("{n} {s:?}");
    std::fs::OpenOptions::new().append(true).open(&p).unwrap().write_all(b"more\n").unwrap();
    s.clear(); n = io::stdin().read_line(&mut s).unwrap(); println!("{n} {s:?}"); let mut b = vec![]; io::stdin().read_to_end(&mut b).unwrap(); println!("{}", b.len());
    std::fs::OpenOptions::new().append(true).open(&p).unwrap().write_all(b"again\n").unwrap(); let mut c = [0u8; 50]; println!("{:?}", io::stdin().read(&mut c)); 
}
