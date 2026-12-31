// Fault (High): Mutual recursion stack overflow (SIGSEGV) due to d96e488 inlining
// large-frame loop callees before `Inliner::recursive` is discovered.
// Place: crates/tovi_opt/src/inline.rs:245 (and Inliner::new / info).
//
// How to see it:
//   rustc --edition 2024 -O x01.rs -o x01_rs && ./x01_rs   # prints "1", exits 0
//   tovi build --release --no-daemon x01.rs -o x01_tovi && ./x01_tovi  # SIGSEGV (exit 139)
// (Baseline S/multi/tovi before d96e488 also prints "1" and exits 0.)

fn big_loop_0(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(3); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_1(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(4); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_2(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(5); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_3(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(6); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_4(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(7); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_5(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(8); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_6(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(9); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}
fn big_loop_7(seed: u64) -> u64 {
    let mut a = [0u64; 60];
    for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(10); }
    let mut s = 0u64;
    for i in 0..60 { s = s.wrapping_add(a[i]); }
    s ^ a[(seed % 60) as usize]
}

fn bb(x: u64) -> u64 {
    if x == 9999999 { bb(x - 1) + bb(x - 2) } else { x }
}

fn rec_a(n: u64, mut s: u64) -> u64 {
    if n == 0 { return s; }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_0(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_1(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_2(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_3(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_4(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_5(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_6(n)); } }
    if n == 999999 { for _ in 0..1 { s = s.wrapping_add(big_loop_7(n)); } }
    rec_b(n - 1, s.wrapping_add(1))
}

fn rec_b(n: u64, s: u64) -> u64 {
    if n == 0 { return s; }
    rec_a(n - 1, s ^ 3)
}

fn main() {
    println!("{}", rec_a(bb(5000), 1));
}
