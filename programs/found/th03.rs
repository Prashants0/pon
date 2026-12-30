// Panics out of functions without a frame, before the frame is there, and with registers of the caller in use.
use std::thread;

struct Say(&'static str, u64);
impl Drop for Say {
    fn drop(&mut self) { println!("{} {}", self.0, self.1); }
}

#[inline(never)]
fn leaf(v: &[u64], i: usize) -> u64 { v[i] }

#[inline(never)]
fn leaf_loop(v: &[u64], a: &[usize]) -> u64 {
    let (mut s, mut t, mut u, mut w) = (0u64, 1u64, 2u64, 3u64);
    for &i in a {
        s = s.wrapping_add(v[i]);
        t = t.wrapping_mul(v[i + 1] | 1);
        u ^= v[i] << 3;
        w = w.rotate_left(5) ^ v[i + 1];
    }
    s ^ t ^ u ^ w
}

// So many values that registers must be saved.
#[inline(never)]
fn wide(v: &[u64], n: usize) -> u64 {
    let (a, b, c, d, e, f, g, h) = (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
    let (i, j, k, l, m, o, p, q) = (a ^ b, b ^ c, c ^ d, d ^ e, e ^ f, f ^ g, g ^ h, h ^ a);
    let (r, s, t, u, w, x, y, z) = (a & i, b & j, c & k, d & l, e & m, f & o, g & p, h & q);
    let mut sum = 0u64;
    for at in 0..n {
        sum = sum.rotate_left(1) ^ v[at] ^ a.wrapping_mul(i) ^ b.wrapping_mul(j) ^ c.wrapping_mul(k) ^ d.wrapping_mul(l)
            ^ e.wrapping_mul(m) ^ f.wrapping_mul(o) ^ g.wrapping_mul(p) ^ h.wrapping_mul(q)
            ^ r.wrapping_mul(s) ^ t.wrapping_mul(u) ^ w.wrapping_mul(x) ^ y.wrapping_mul(z);
    }
    sum
}

// The frame comes after the first check.
#[inline(never)]
fn late(v: &[u64], i: usize, d: u64) -> u64 {
    if v[i] < 2 { return 100 / d; }
    late(v, i + 1, d) + late(v, i + 2, d)
}

// The same with something to clean up.
#[inline(never)]
fn late_with(v: &[u64], i: usize) -> u64 {
    if v[i] == 0 { return 7; }
    let s = Say("late", v[i]);
    late_with(v, i + 1) + s.1
}

#[inline(never)]
fn divide(a: u64, b: u64) -> u64 { a / b }

// Many values live across calls, used again when cleaning up.
#[inline(never)]
fn holds(v: &[u64], i: usize, how: u32) -> u64 {
    let a = Say("a", v[0] + 1);
    let b = Say("b", v[1] * 3);
    let c = Say("c", v[2] ^ 5);
    let x = match how {
        0 => leaf(v, i),
        1 => leaf_loop(v, &[0, 1, i]),
        2 => wide(v, i),
        3 => late(v, i, 1),
        4 => late(v, 7, i as u64),
        5 => late_with(v, i),
        6 => divide(v[3], i as u64),
        _ => v[i] / v[7],
    };
    a.1 ^ b.1 ^ c.1 ^ x
}

fn main() {
    let v: Vec<u64> = vec![9, 8, 7, 6, 5, 4, 3, 0];
    let mut bad = 0;
    for how in 0..8 {
        for i in [0usize, 1, 5, 6, 7, 8, 9, 100] {
            println!("-- {how} {i}");
            let w = v.clone();
            match thread::spawn(move || { let _s = Say("thread", 1); holds(&w, i, how) }).join() {
                Ok(x) => println!("= {x}"),
                Err(e) => {
                    bad += 1;
                    let m = e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string()));
                    println!("! {m:?}");
                }
            }
        }
    }
    println!("{bad} panics");
    let _end = Say("main", 2);
    println!("{}", holds(&v, 8, 2));
}
