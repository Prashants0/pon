//! Time to scan a file of about 3,000 functions and to lower each of them.
//! `cargo run --release -p tovi_front --example timing [FILE]`
use tovi_front::{Sigs, lower_fn, scan};
use std::fmt::Write;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn main() {
    let src = std::env::args().nth(1).map_or_else(|| generate(3000), |f| std::fs::read_to_string(f).expect("a file"));
    let lines = src.matches('\n').count();
    println!("{} KB, {lines} lines", src.len() / 1000);
    let items = scan(&src).unwrap_or_else(|d| panic!("{d:#?}"));
    let mut sigs = Sigs::new();
    for i in &items {
        let s = sigs.intern(&i.name);
        sigs.set(s, Some(i.sig.clone()));
    }
    let (mut scanning, mut lowering, mut interning) = (vec![], vec![], vec![]);
    let mut insts = 0;
    for _ in 0..200 {
        scanning.push(time(|| { black_box(scan(black_box(&src)).is_ok()); }));
        interning.push(time(|| {
            let mut s = Sigs::new();
            for i in &items { black_box(s.intern(&i.name)); }
        }));
        lowering.push(time(|| {
            insts = 0;
            for i in &items {
                match lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) {
                    Ok(l) => insts += black_box(l).ir.insts.len(),
                    Err(d) => panic!("{}: {d:#?}", i.name),
                }
            }
        }));
    }
    let ms = |v: &mut Vec<Duration>| {
        v.sort();
        (v[0].as_secs_f64() * 1e3, v[v.len() / 2].as_secs_f64() * 1e3)
    };
    let (best, median) = ms(&mut scanning);
    println!("scan:     {median:.3} ms median, {best:.3} ms best");
    let (best, median) = ms(&mut interning);
    println!("intern:   {median:.3} ms median, {best:.3} ms best");
    let (best, median) = ms(&mut lowering);
    let per = |t: f64| t * 1e3 / items.len() as f64;
    println!("lower_fn: {median:.3} ms median, {best:.3} ms best, one thread");
    println!("          {:.2} us per function median, {:.2} best; {insts} instructions", per(median), per(best));
}

fn time(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

fn generate(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        let k = i % 97 + 2;
        let prev = |d: usize| i.saturating_sub(d * 5 + 5 + i % 5) / 5 * 5;
        let _ = match i % 5 {
            // Takes u64 and returns u64; the others call this kind.
            0 => writeln!(s, "
fn collatz_{i}(start: u64) -> u64 {{
    let mut n = start;
    let mut steps = {k};
    while n > 1 {{
        n = if n % 2 == 0 {{ n / 2 }} else {{ n * 3 + 1 }};
        steps += 1;
    }}
    steps
}}"),
            1 => writeln!(s, "
fn mix_{i}(a: i32, b: i32, scale: u32) -> i32 {{
    let shifted = a.wrapping_mul({k}) ^ (b >> 3);
    let mut total = shifted & 0xffff;
    if total > b && a != {k} {{
        total = total - b / {k};
    }} else {{
        total += (scale % 7) as i32;
    }}
    total
}}"),
            2 => writeln!(s, "
fn sum_{i}(limit: u64) -> u64 {{
    // Adds up every number that passes the filter.
    let mut i = 0;
    let mut sum: u64 = 0;
    loop {{
        if i >= limit {{ break sum; }}
        if i % {k} != 0 {{ sum = sum.wrapping_add(i * i); }}
        i += 1;
    }}
}}"),
            3 => writeln!(s, "
fn report_{i}(count: usize, verbose: bool) {{
    let first = collatz_{}(count as u64 + {k});
    let second = collatz_{}(first % 1000 + 1);
    if verbose || first > second {{
        println!(\"step {i}: {{first}} then {{}}\", second);
    }}
    assert!(first + second > 0);
    assert_ne!(count, {k}999);
}}", prev(1), prev(2)),
            _ => writeln!(s, "
fn clamp_{i}(value: i64, low: i64, high: i64) -> i64 {{
    let result = if value < low {{
        low
    }} else if value > high {{
        return high - {k};
    }} else {{
        value * 2 - (low + high) / 2
    }};
    result
}}"),
        };
    }
    s + "\nfn main() {\n    report_3(10, true);\n}\n"
}
