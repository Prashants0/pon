fn main() { for x in std::env::args().skip(1) { println!("{}", x.len()); } for (k, v) in std::env::vars() { println!("{k} {v}"); } }
