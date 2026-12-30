// The end of a loop that many ways lead to is written once more for each of them in release code: with `continue`, `break`, loops in
// loops, values that change places on the way back, and decimals.
#[derive(Clone, Copy, Debug)]
enum Op { Push(i64), Add, Mul, Swap, Drop, Dup, Jump(usize), Halt }

fn machine(code: &[Op], start: i64, most: u32) -> (i64, u32) {
    let (mut stack, mut at, mut turns) = (vec![start], 0, 0u32);
    while at < code.len() {
        turns += 1;
        if turns > most { break; }
        match code[at] {
            Op::Push(v) => stack.push(v),
            Op::Add => { let b = stack.pop().unwrap_or(1); let a = stack.pop().unwrap_or(2); stack.push(a.wrapping_add(b)); }
            Op::Mul => { let b = stack.pop().unwrap_or(3); let a = stack.pop().unwrap_or(5); stack.push(a.wrapping_mul(b)); }
            Op::Swap => { let n = stack.len(); if n > 1 { stack.swap(n - 1, n - 2); } }
            Op::Drop => { stack.pop(); }
            Op::Dup => if let Some(&x) = stack.last() { stack.push(x) },
            Op::Jump(to) => if stack.pop() != Some(0) { at = to; continue; },
            Op::Halt => break,
        }
        at += 1;
    }
    let mut total = 0i64;
    while let Some(x) = stack.pop() { total = total.wrapping_mul(31).wrapping_add(x); }
    (total, turns)
}

fn places(text: &[u8], mut a: u64, mut b: u64, mut c: u64) -> [u64; 4] {
    let mut kept = 0;
    for (i, &x) in text.iter().enumerate() {
        match x % 7 {
            0 => (a, b) = (b, a),
            1 => (a, b, c) = (b, c, a),
            2 => { if a > b { continue; } c ^= i as u64; }
            3 => b = b.wrapping_mul(a | 1),
            4 => { kept = c; c = a; }
            5 => if c % 2 == 0 { a = kept; } else { kept += 1; },
            _ => { a = a.rotate_left(5) ^ b; }
        }
        if a == b { a += 1; }
    }
    [a, b, c, kept]
}

fn decimals(steps: &[u8], mut x: f64, mut y: f64) -> (f64, f64, u32) {
    let (mut i, mut n) = (0, 0);
    loop {
        if i >= steps.len() { break; }
        let s = steps[i];
        i += 1;
        if s < 60 { x = x * 0.5 + y; n += 1; }
        else if s < 120 { (x, y) = (y, x); }
        else if s < 180 { if x > y { y += 1.25; continue; } x += 0.75; }
        else { y = y * 0.5 - x; n += 2; }
        if n > 100 { n = 0; x = 0.5; }
    }
    (x, y, n)
}

fn grid(cells: &[u8], width: usize) -> (u32, u32, usize) {
    let (mut walls, mut runs, mut longest) = (0, 0, 0);
    'rows: for row in cells.chunks(width) {
        let mut run = 0;
        for &c in row {
            match c % 5 {
                0 => { walls += 1; run = 0; }
                1 => { run += 1; if run == 1 { runs += 1; } }
                2 => { if run > 9 { continue 'rows; } run += 1; }
                3 => continue,
                _ => { longest = longest.max(run); run = 0; }
            }
            longest = longest.max(run);
        }
        if walls > 5000 { break; }
    }
    (walls, runs, longest)
}

fn main() {
    let mut r = 88172645463325252u64;
    let mut next = || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r };
    let mut check = 0u64;
    let mut add = |x: u64| check = check.wrapping_mul(1_000_003).wrapping_add(x);
    for round in 0..400usize {
        let n = round % 41;
        let mut code = vec![];
        for _ in 0..n {
            let x = next();
            code.push(match x % 9 { 0 | 1 => Op::Push((x >> 8) as i64 % 50), 2 => Op::Add, 3 => Op::Mul, 4 => Op::Swap, 5 => Op::Drop, 6 => Op::Dup, 7 => Op::Jump((x >> 8) as usize % (n + 2)), _ => if x >> 60 == 0 { Op::Halt } else { Op::Add } });
        }
        let (a, b) = machine(&code, round as i64, 300);
        add(a as u64);
        add(b as u64);
        let bytes: Vec<u8> = (0..n * 7).map(|_| (next() >> 11) as u8).collect();
        for x in places(&bytes, round as u64, 3, 5) { add(x); }
        let (x, y, k) = decimals(&bytes, 1.5, round as f64);
        add(x.to_bits());
        add(y.to_bits() ^ k as u64);
        let (w, u, l) = grid(&bytes, 1 + round % 13);
        add(w as u64 * 7 + u as u64);
        add(l as u64);
        if round % 80 == 7 { println!("{a} {b} {x:.6} {y:.6} {w} {u} {l}"); }
    }
    println!("{check}");
}
