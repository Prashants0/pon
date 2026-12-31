//! `match` of many numbers becomes a jump through a table if it has 16 parts or more.
/// Once as a value, and once with arms that change something, which nothing but a jump can choose.
macro_rules! both {
    ($name:ident, $to:ident, $x:ident, $t:ty, $q:ident, $($p:pat $(if $g:expr)? => $e:expr),*) => {
        fn $name($x: $t, $q: u64) -> u64 { match $x { $($p $(if $g)? => $e),* } }
        fn $to($x: $t, $q: u64, all: &mut [u64]) { match $x { $($p $(if $g)? => { let k = all.len() - 1; all[($q % 5) as usize] ^= $e; all[k] += 1 })* } }
    };
}
both! { dense, dense_to, x, u8, q, 0 => q + 1, 1 => q ^ 5, 2 => q * 3, 3 => q >> 2, 4 => !q, 5 => q.rotate_left(9), 6 => q | 64, 7 => q & 77, 8 => 0, 9 => q + 9, 10 => q * 11, 11 => q ^ 11, 12 => q | 12, 13 => 13, 14 => q / 14, 15 => q % 15, _ => q }
both! { holes, holes_to, x, i32, q, -7 => 1, -3..=2 => q, 5 | 6 | 9 => q + 2, 7 => q * 7, 12 => q ^ 12, 20..=29 => q | 1, 31 => q << 3, 33 => 33, 35 => q ^ 35, 36 => 36, 38 => q / 38, _ => 1000 }
both! { far, far_to, x, i64, q, 5_000_000_000 => q, 5_000_000_001 => q + 1, 5_000_000_002 => q * 5, 5_000_000_004 => q ^ 4, 5_000_000_005 => 5, 5_000_000_006 => q / 3, 5_000_000_009 => q % 7, 5_000_000_011 => 11, 5_000_000_012 => q + 12, 5_000_000_013 => q ^ 13, 5_000_000_015 => 15, 5_000_000_016 => q * 16, 5_000_000_017 => q % 17, _ => 9 }
both! { low, low_to, x, i64, q, i64::MIN => q, -9223372036854775807 => q + 1, -9223372036854775806 => q * 5, -9223372036854775805 => q ^ 4, -9223372036854775804 => 5, -9223372036854775803 => q / 3, -9223372036854775802 => q | 6, -9223372036854775801 => q % 7, -9223372036854775800 => 8, -9223372036854775799 => q >> 9, -9223372036854775798 => q ^ 10, -9223372036854775797 => 11, -9223372036854775796 => q * 12, -9223372036854775795 => q + 13, -9223372036854775794 => 14, -9223372036854775793 => q & 15, -9223372036854775792 => q ^ 16, -9223372036854775791 => 17, _ => 9 }
both! { high, high_to, x, u64, q, u64::MAX => q, 18446744073709551614 => q + 1, 18446744073709551613 => q * 5, 18446744073709551612 => q ^ 4, 18446744073709551611 => 5, 18446744073709551610 => q / 3, 18446744073709551609 => q | 6, 18446744073709551608 => q % 7, 18446744073709551607 => 8, 18446744073709551606 => q >> 9, 18446744073709551605 => q ^ 10, 18446744073709551604 => 11, 18446744073709551603 => q * 12, 18446744073709551602 => q + 13, 18446744073709551601 => 14, 18446744073709551600 => q & 15, 18446744073709551599 => q ^ 16, 18446744073709551598 => 17, _ => 9 }
both! { small, small_to, x, i8, q, -128 => q, -127 => q + 1, -126 => q * 5, -125 => q ^ 4, -124 => 24, -122 => q | 22, -121 => q % 21, -120 => 20, 118 => q ^ 18, 119 => 19, 120 => q + 20, 122 => q * 22, 123 => 23, 124 => q / 24, 126 => q + 8, 127 => q % 9, _ => 1 }
/// Two groups that are far from each other: each has a table.
both! { groups, groups_to, x, u32, q, 100 => q, 101 => q + 1, 102 => q * 5, 103 => q ^ 4, 104 => 5, 105 => q / 3, 106 => q | 6, 107 => q % 7, 108 => 8, 109 => q >> 9, 110 => q ^ 10, 111 => 11, 112 => q * 12, 113 => q + 13, 114 => 14, 115 => q & 15, 116 => q ^ 16, 117 => 17, 900000 => q, 900001 => q + 1, 900002 => q * 5, 900003 => q ^ 4, 900004 => 5, 900005 => q / 3, 900006 => q | 6, 900007 => q % 7, 900008 => 8, 900009 => q >> 9, 900010 => q ^ 10, 900011 => 11, 900012 => q * 12, 900013 => q + 13, 900014 => 14, 900015 => q & 15, 900016 => q ^ 16, 900017 => 17, _ => 77 }
both! { guards, guards_to, x, u16, q, 1 => 1, 2 if q % 2 == 0 => 2, 2 | 3 => 3, 4 if q > 9 => q, 5 => 5, 6 => q + 6, 7 if q == 3 => 0, 8 => q * 8, 9 => 9, 10 if q < 2 => q, 10 => 10, 11 => q ^ 11, 12 => q + 12, 13 | 15 => 13, 14 => q / 14, 16 => q % 16, 17 => 17, 18 => q * 18, _ => 100 }
both! { letters, letters_to, c, char, q, 'a' => q, 'b' | 'x' => q + 1, 'c'..='f' => q * 2, 'g' => 7, 'h' => q ^ 1, 'i' => q >> 1, 'j' => 10, 'k' => q + 11, 'l' => q ^ 12, 'm' => 13, 'n' | 'p' => q * 14, 'o' => q % 15, 'q' => 16, 'r' => q | 17, 's' => 18, 't' => q / 19, '\u{10FFFF}' => 1, _ => 0 }
/// Arms that go around the loop, leave it, or change several variables at once.
fn machine(code: &[u8]) -> (u64, u64, usize) {
    let (mut a, mut b, mut at, mut steps) = (1u64, 2u64, 0, 0);
    while at < code.len() && steps < 500 {
        steps += 1;
        let op = code[at];
        at += 1;
        match op {
            0 => continue,
            1 => (a, b) = (b, a),
            2 => { a = a.wrapping_mul(3); continue }
            3 => b ^= a,
            4 => if a % 2 == 0 { at = 0 },
            5 => { let c = a; a = b.wrapping_add(c); b = c }
            6 => { print!("{a} "); continue }
            7 => a = 7,
            8 => return (a, b, at),
            9 => b = b.rotate_left(a as u32 & 63),
            10 => break,
            11 => { b = a; at += 1 }
            12 => a = b.wrapping_mul(12),
            13 => { (a, b) = (b ^ 13, a >> 1); continue }
            14 => b = 14,
            15 => a |= 1 << 15,
            16 => { a = a.wrapping_sub(b); b = a }
            17 => if b > a { continue },
            18 => return (b, 18, at),
            _ => { a = a.wrapping_add(1); b = b.wrapping_add(2) }
        }
        a = a.wrapping_add(steps);
    }
    (b, a, steps as usize)
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Op { Halt, Nop, Load, Move, Add, Sub, Mul, Jump, Call, Ret }
fn decode(x: u8) -> Result<Op, u8> {
    Ok(match x { 0 => Op::Halt, 1 => Op::Nop, 2 => Op::Load, 3 => Op::Move, 0x10 => Op::Add, 0x11 => Op::Sub, 0x12 => Op::Mul, 0x40 => Op::Jump, 0x20 => Op::Nop, 0x22 => Op::Sub, 0x24 => Op::Mul, 0x26 => Op::Load, 0x28 => Op::Ret, 0x50 => Op::Call, 0x51 => Op::Ret, other => return Err(other) })
}
fn values(op: Op) -> (i64, bool, f64, char, &'static str) {
    match op {
        Op::Halt => (-1, true, 0.5, 'h', "halt"), Op::Nop => (0, false, 1.5, 'n', "nop"), Op::Load => (1 << 40, true, -0.0, 'l', "load"), Op::Move => (3, true, 9.0, 'é', "mv"),
        Op::Add => (4, false, 1e300, '+', "add"), Op::Sub => (-5, false, 2.0, '-', "sub"), Op::Mul => (6, true, 3.0, '*', ""), Op::Jump => (7, false, 4.0, 'j', "j"),
        Op::Call => (8, false, 5.0, 'c', "call"), Op::Ret => (i64::MIN, true, 6.0, '\u{10FFFF}', "ret"),
    }
}
fn days(month: u32) -> Option<u32> { Some(match month { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 => 28, _ => return None }) }
/// Only constants come out, from a table without a jump.
fn code(x: u8) -> u64 { match x { 0 => 7, 1 => 3, 2 => 99, 3 => 5, 4 => 1 << 40, _ => 0 } }
fn ends(x: i8) -> i32 { match x { -128 => 7, -127 => -3, 125 => 5, 126 => i32::MIN, 127 => 4, _ => 1 } }
fn big(x: i64) -> f64 { match x { 5_000_000_000 => 0.5, 5_000_000_001 => -0.0, 5_000_000_002 => 1e300, 5_000_000_004 => 2.5, 5_000_000_005 => 7.0, _ => 1.0 } }
fn sign(c: char) -> char { match c { '(' => ')', '[' => ']', '{' => '}', '\'' | '"' => c, '<'..='>' => '=', _ => '?' } }
fn week(x: usize) -> (u8, i16) { match x % 7 { 0 => (1, -1), 1 => (2, 300), 2 => (9, 5), 3 => (4, 0), 4 => (0, -300), 5 => (6, 6), _ => (7, 7) } }
fn other(x: u32) -> u32 { let y = match x { 10 => 7, 11 => 3, 12 => 99, 13 => 5, 14 => 6, _ => return x.wrapping_mul(x) }; y + x }
fn main() {
    for x in 0..=255u8 { print!("{} {} ", code(x), ends(x as i8)) }
    for x in (-3..9).chain(4_999_999_998..5_000_000_008) { print!("{:?} ", big(x)) }
    for c in ('\0'..='\u{80}').chain(['\u{10FFFF}']) { print!("{} ", sign(c)) }
    for x in 0..20 { print!("{:?} {} ", week(x as usize), other(x)) }
    println!("{}", other(u32::MAX));
    for q in [0, 1, 3, 10, 1u64 << 33] {
        let mut all = vec![0u64; 7];
        for x in 0..=20 { dense_to(x, q, &mut all); guards_to(x as u16, q, &mut all) }
        println!("{all:?}");
        for x in (-10..40).chain([i32::MIN, i32::MAX, 1 << 16]) { holes_to(x, q, &mut all); groups_to(x as u32, q, &mut all) }
        println!("{all:?}");
        for x in 4_999_999_998..5_000_000_020 { far_to(x, q | 1, &mut all); far_to(x as i32 as i64, q, &mut all) }
        println!("{all:?}");
        for x in 0..21 { low_to(i64::MIN + x, q, &mut all); low_to(x, q, &mut all); high_to(u64::MAX - x as u64, q, &mut all); high_to(x as u64, q, &mut all) }
        println!("{all:?}");
        for x in i8::MIN..=i8::MAX { small_to(x, q, &mut all) }
        for c in ('`'..='z').chain(['A', '\0', '\u{10FFFE}', '\u{10FFFF}']) { letters_to(c, q, &mut all) }
        for x in (95..125).chain(899_995..900_025) { groups_to(x, q, &mut all) }
        println!("{all:?}");
        for x in 0..=20 { print!("{} {} ", dense(x, q), guards(x as u16, q)) }
        for x in (-10..40).chain([i32::MIN, i32::MAX, 1 << 16, 256 + 5]) { print!("{} ", holes(x, q)) }
        for x in 4_999_999_998..5_000_000_020 { print!("{} {} ", far(x, q | 1), far(x as i32 as i64, q)) }
        for x in 0..21 { print!("{} {} {} ", low(i64::MIN + x, q), high(u64::MAX - x as u64, q), high(x as u64, q)) }
        for x in i8::MIN..=i8::MAX { print!("{} ", small(x, q)) }
        for c in ('`'..='z').chain(['A', '\0', '\u{10FFFE}', '\u{10FFFF}']) { print!("{} ", letters(c, q)) }
        for x in (95..125).chain(899_995..900_025) { print!("{} ", groups(x, q)) }
        println!();
    }
    let mut x = 1u32;
    for n in 0..60 {
        let code: Vec<u8> = (0..n).map(|_| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 24) as u8 % if n % 2 == 0 { 20 } else { 40 } }).collect();
        println!("{:?}", machine(&code));
    }
    for x in 0..=255 { match decode(x) { Ok(op) => print!("{op:?} {:?} ", values(op)), Err(e) => print!("{e} ") } }
    println!();
    for m in 0..15 { print!("{:?} ", days(m)) }
    println!();
}
