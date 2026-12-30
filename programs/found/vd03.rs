// SLOWER, --release only, pon-threads2 927946c4 against its base 611ba2c4: a function that has something to clean up on a panic no longer
// gets the bodies of small functions that could panic (pon_opt/src/lib.rs `run`: can_unwind; THREAD, ROTATE, TAIL, PEEL are off too).
// Million instructions / cycles, rustc -O | base | now: argument 0: 155/44 | 391/148 | 1005/199; argument 1: 195/130 | 214/134 | 495/219.
struct Timer(&'static str); impl Drop for Timer { fn drop(&mut self) { println!("{} finished", self.0) } }
struct Grid { d: Vec<i64>, w: usize }
impl Grid {
    fn at(&self, x: usize, y: usize) -> i64 { self.d[y * self.w + x] }
    fn put(&mut self, x: usize, y: usize, n: i64) { let i = y * self.w + x; self.d[i] = n }
}
fn work(n: usize, rounds: usize) -> i64 {
    let _t = Timer("work");
    let mut v = Grid { d: vec![1; n * n], w: n };
    let mut s = 0i64;
    for r in 0..rounds { for y in 1..n { for x in 1..n {
        let z = v.at(x - 1, y) ^ v.at(x, y - 1);
        s = s.wrapping_add(z);
        v.put(x, y, z.wrapping_add(r as i64));
    } } }
    s
}
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } fn below(&mut self, n: u64) -> usize { (self.next() % n) as usize } }
fn count(rounds: usize) -> usize {
    let _t = Timer("count");
    let mut b = vec![0usize; 64]; let mut r = Rng(88172645463325252);
    for _ in 0..rounds { let i = r.below(b.len() as u64); b[i] += 1; }
    b[3]
}
fn plain(rounds: usize) -> u64 { let _t = Timer("plain"); let v: Vec<u64> = (0..1000).collect(); let mut s = 0u64; for r in 0..rounds { for x in &v { if x % 3 == 0 { s = s.wrapping_add(*x) } else { s ^= r as u64 } } } s }
fn main() { let k = std::env::args().nth(1).unwrap_or(String::from("0")); if k == "0" { println!("{}", work(200, 500)) } else if k == "1" { println!("{}", count(20_000_000)) } else { println!("{}", plain(20_000)) } }
