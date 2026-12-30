fn main() { let mut s = String::from("aéb"); let n = std::env::args().count(); let mut b = [0u8; 1];
    println!("{:?}", s.split_at_mut(n)); println!("{:?}", s.split_at_mut_checked(n + 1)); println!("{:?}", s.split_at_mut_checked(9));
    println!("{}", 'x'.encode_utf8(&mut b)); println!("{:?} {:?}", "𝄞".chars().next().unwrap().encode_utf8(&mut [0; 7]), '€'.encode_utf8(&mut [0; 3]).len());
    let _ = s.split_at_mut(17); }
