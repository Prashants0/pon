// STACK REGRESSION at f6080dc, Apple arm64, 1 MiB stack.
// tovi build --no-daemon --release ua03.rs -o u
// In zsh: (ulimit -c 0; ulimit -s 1024; ./u 8000)
// f6080dc release crashes (139, 3/3). At 5000 it prints 5007.
// tovi31 --release and rustc --edition 2024 -O print 8007, both also pass at 20000.
// RefCell now keeps the array inline. Rust does not promise a depth limit.
use std::cell::RefCell;

fn rec(n: usize) -> usize {
    if n == 0 { return 7; }
    let v = RefCell::new([n; 16]);
    let g = v.borrow();
    let x = rec(n - 1);
    x ^ g[0]
}

fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    println!("{}", rec(n));
}
