#[inline(never)] fn black_box<T>(x: T) -> T { x }
fn deep(n: u64) -> u64 { let a = [n; 16]; if n == 0 { 0 } else { black_box(a)[3] - n + 1 + deep(n - 1) } }
fn forever(n: u64) -> u64 { let a = [n; 64]; black_box(&a); 1 + forever(black_box(n + 1)) + a[(n % 64) as usize] }
fn big(n: u64) -> u64 { let a = [n as u8; 300_000]; black_box(&a); if n == 0 { 0 } else { a[(n % 1000) as usize] as u64 + big(n - 1) } }
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0); } }
fn main() {
    let k: u32 = std::env::args().nth(1).unwrap().parse().unwrap(); println!("start");
    match k {
        0 => println!("{}", deep(20_000)), 1 => println!("{}", forever(1)), 2 => println!("{}", big(20)), 3 => println!("{}", big(1000)),
        4 => { let x: i32 = black_box(i32::MAX); println!("{}", x + 1); } 5 => { let z = black_box(0); println!("{}", 1 / z); } 6 => { let a = [1, 2, 3]; println!("{}", a[black_box(7)]); }
        7 => { let o: Option<i32> = black_box(None); o.unwrap(); } 8 => { let r: Result<i32, String> = Err("é\n\"q\"".into()); r.expect("msg"); }
        9 => std::process::exit(256 + 5), 10 => std::process::exit(-1), 11 => { let v: Vec<u8> = Vec::with_capacity(black_box(usize::MAX / 2)); println!("{}", v.len()); } 12 => { let v = vec![1u8; black_box(1usize << 46)]; println!("{}", v[5]); }
        13 => { let _d = D(1); panic!("with drop"); } 14 => { let mut v = vec![0u8; 700_000_000]; for i in (0..v.len()).step_by(4096) { v[i] = 1; } println!("{}", v.iter().map(|x| *x as u64).sum::<u64>()); }
        15 => { let b: Box<dyn Fn()> = Box::new(|| panic!("inside")); b(); } 16 => unreachable!("x {}", 3), 17 => { let c = std::cell::RefCell::new(1); let _a = c.borrow_mut(); let _b = c.borrow_mut(); }
        18 => { let s = "héllo"; println!("{}", &s[0..black_box(2)]); } 19 => { let v: Vec<Vec<u64>> = (0..200_000).map(|i| vec![i; (i % 97) as usize]).collect(); println!("{}", v.iter().flatten().sum::<u64>()); }
        _ => {}
    }
}
