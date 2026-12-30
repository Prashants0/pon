// What a function returns in a loop: bytes of the last turn's result must never be seen in this turn's.
#[derive(Clone, Copy, PartialEq, Debug)]
enum State { Idle, Name { from: usize, bad: bool }, Number { value: u32, dots: u8 }, Real(f64), Pair(i8, u64), Letter(char) }

fn step(s: State, b: u8, at: usize) -> State {
    match (s, b) {
        (State::Idle, 0..=2) => State::Name { from: at, bad: b == 1 },
        (State::Idle, 3..=5) => State::Number { value: b as u32 * 1000, dots: b },
        (State::Idle, 6) => State::Real(at as f64 / 4.0),
        (State::Idle, 7) => State::Pair(-(at as i8 & 15), at as u64 * 1_000_003),
        (State::Idle, _) => State::Letter((b'a' + b) as char),
        (State::Name { from, bad }, 0..=5) => State::Name { from, bad: !bad },
        (State::Number { value, dots }, 0..=6) => State::Number { value: value.wrapping_mul(7) + b as u32, dots: dots ^ 1 },
        (State::Real(x), 0..=4) if x < 1e6 => State::Real(x * 1.5 + b as f64),
        (State::Pair(a, n), 1..=6) => State::Pair(a.wrapping_add(b as i8), n ^ (n >> 3)),
        (State::Letter(c), 2..=9) if c < 'z' => State::Letter(char::from_u32(c as u32 + 1).unwrap()),
        _ => State::Idle,
    }
}

fn weigh(s: &State) -> u64 {
    match *s {
        State::Idle => 1,
        State::Name { from, bad } => from as u64 * 2 + bad as u64,
        State::Number { value, dots } => value as u64 * 5 + dots as u64,
        State::Real(x) => x.to_bits() >> 7,
        State::Pair(a, n) => n.wrapping_add(a as u64),
        State::Letter(c) => c as u64,
    }
}

impl State {
    fn next(&self, b: u8) -> State { if let State::Pair(a, n) = *self { if a > 0 { return State::Pair(-a, n + b as u64) } } step(*self, b, 77) }
    fn go(&mut self, b: u8) { *self = step(*self, b, 5) }
}

/// The slot of the result is written in some turns only.
fn half(b: u8) -> Option<(u32, char)> { if b & 1 == 0 { Some((b as u32 * 3, (b'A' + b) as char)) } else { None } }
fn parse(b: u8) -> Result<u64, String> { if b == 9 { Err(format!("nine after {b}")) } else { Ok(b as u64 + half(b).map_or(0, |p| p.0 as u64)) } }

/// The place that the result goes to is one the call looks at, or a part of something larger.
struct Both { a: State, b: State, last: Option<(u32, char)> }
fn swap(x: &Both, b: u8) -> Both { Both { a: x.b, b: step(x.a, b, 3), last: half(b).or(x.last) } }

fn nested(bytes: &[u8]) -> (u64, State) {
    let (mut sum, mut s) = (0u64, State::Idle);
    for row in bytes.chunks(5) {
        let mut t = s;
        for (i, &b) in row.iter().enumerate() {
            t = step(t, b, i);
            if t == State::Idle { continue }
            if b == 8 { break }
            sum = sum.wrapping_mul(31).wrapping_add(weigh(&t));
        }
        s = if row[0] > 4 { t } else { step(t, row[0], 1) };
    }
    (sum, s)
}

fn main() {
    let mut r = 2463534242u32;
    let bytes: Vec<u8> = (0..4000).map(|_| { r ^= r << 13; r ^= r >> 17; r ^= r << 5; (r >> 8) as u8 % 10 }).collect();
    let (mut s, mut sum) = (State::Idle, 0u64);
    for (i, &b) in bytes.iter().enumerate() { s = step(s, b, i); sum = sum.wrapping_mul(31).wrapping_add(weigh(&s)); }
    println!("{s:?} {sum}");
    let mut s = State::Letter('q');
    for &b in &bytes { s = s.next(b); sum = sum.rotate_left(5) ^ weigh(&s); s.go(b ^ 1); sum = sum.wrapping_add(weigh(&s)); }
    println!("{s:?} {sum}");
    println!("{:?}", nested(&bytes));
    let mut both = Both { a: State::Idle, b: State::Real(2.5), last: None };
    for &b in &bytes { both = swap(&both, b); sum = sum.wrapping_mul(17) ^ weigh(&both.a) ^ weigh(&both.b) << 9 ^ both.last.map_or(7, |l| l.0 as u64 * l.1 as u64); }
    println!("{:?} {:?} {:?} {sum}", both.a, both.b, both.last);
    let (mut seen, mut errors) = ((0u32, '-'), 0);
    for &b in &bytes {
        let h = half(b);
        if let Some(p) = h { seen = (seen.0.wrapping_mul(3) + p.0, p.1) }
        match parse(b) { Ok(n) => sum += n, Err(e) => errors += e.len() }
        let kept = if let Some(p) = half(b / 2) { p } else { seen };
        sum = sum.wrapping_mul(13) ^ kept.0 as u64 ^ kept.1 as u64;
    }
    println!("{seen:?} {errors} {sum}");
    // An array of states, each of which goes its own way.
    let mut all = [State::Idle; 6];
    for (i, &b) in bytes.iter().enumerate() { let k = i % 6; all[k] = step(all[k], b, i); if b == 0 { all[5 - k] = all[k].next(3) } }
    println!("{all:?}");
}
