//! Arrays and slices taken apart by patterns, with elements that own something.
const SEEDS: u64 = 1;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

#[derive(Debug, Clone, PartialEq)]
enum Token { Word(String), Number(i64), Open, Close, Many(Vec<Token>) }

fn word(r: &mut Rng) -> String { ["a", "bc", "def", "", "longer than any other"][r.below(5)].to_string() }
fn token(r: &mut Rng, deep: usize) -> Token {
    match r.below(if deep == 0 { 4 } else { 5 }) {
        0 => Token::Word(word(r)),
        1 => Token::Number(r.below(4) as i64),
        2 => Token::Open,
        3 => Token::Close,
        _ => { let n = r.below(5); Token::Many((0..n).map(|_| token(r, deep - 1)).collect()) }
    }
}

/// What the first tokens stand for, and the others.
fn parse(list: &[Token]) -> Option<(i64, &[Token])> {
    match list {
        [Token::Open, inner @ .., Token::Close] if inner.len() < 3 => Some((inner.len() as i64, &[])),
        [Token::Open, rest @ ..] => match parse(rest)? {
            (n, [Token::Close, rest @ ..]) => Some((n * 2, rest)),
            (n, [Token::Number(m @ 1..=2), Token::Close, rest @ ..]) => Some((n + m, rest)),
            _ => None,
        },
        [Token::Number(n), rest @ ..] => Some((*n, rest)),
        [Token::Many(all), ..] => parse(all).map(|(n, rest)| (n + rest.len() as i64, &list[1..])),
        [Token::Word(w), .., Token::Word(v)] if w == v => Some((100, &[])),
        [Token::Word(w), rest @ ..] => Some((w.len() as i64, rest)),
        [Token::Close, ..] | [] => None,
    }
}
fn change(list: &mut [Token]) -> usize {
    match list {
        [Token::Number(a), .., Token::Number(b)] => { std::mem::swap(a, b); *a += 1; 1 }
        [first, rest @ .., Token::Open] => { *first = Token::Close; 1 + change(rest) }
        [Token::Many(all), rest @ ..] => { all.push(Token::Open); let n = change(all); n + change(rest) }
        [Token::Word(w), second, ..] => { w.push('!'); *second = Token::Word(w.clone()); 2 }
        [_, rest @ ..] => change(rest),
        [] => 0,
    }
}
/// Some of the elements go out of the array, and the others end with it.
fn take(list: [Token; 4], how: usize) -> String {
    match list {
        [Token::Word(a), Token::Word(b), ..] => a + &b,
        [Token::Many(all), .., Token::Many(more)] => format!("{all:?} {more:?}"),
        [first, middle @ .., last] if how == 1 => format!("{first:?} {middle:?} {last:?}"),
        [_, rest @ ..] if how == 2 => { let [a, .., c] = rest; format!("{c:?} {a:?}") }
        [x @ (Token::Word(_) | Token::Many(_)), _, y, _] => { let all = [y, x]; format!("{all:?}") }
        [.., x] => format!("{x:?}"),
    }
}
fn parts(list: [Token; 4], how: usize) -> usize {
    let mut list = list;
    if how == 0 {
        let [a, _, c, _] = list;
        let [_, ref b, ..] = list;
        return [&a, b, &c].iter().filter(|t| matches!(t, Token::Many(_))).count();
    }
    if how == 1 {
        let [front @ .., last] = list;
        list = [last, Token::Open, Token::Word(format!("{}", front.len())), Token::Close];
    }
    let [ref mut a, .., ref mut d] = list;
    std::mem::swap(a, d);
    list.iter().filter(|t| matches!(t, Token::Word(_))).count()
}

fn main() {
    for seed in 1..=SEEDS {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut sum = 0;
        for turn in 0..400 {
            let n = r.below(7);
            let mut list: Vec<Token> = (0..n).map(|_| token(&mut r, 2)).collect();
            let found = parse(&list).map(|(n, rest)| (n, rest.len()));
            let changed = change(&mut list);
            let four: [Token; 4] = std::array::from_fn(|_| token(&mut r, 1));
            let how = r.below(4);
            let text = take(four.clone(), how);
            let count = parts(four, how);
            if turn % 40 == 0 { println!("{found:?} {changed} {list:?} {text} {count}") }
            for b in format!("{found:?} {changed} {list:?} {text} {count}").bytes() { sum = (sum * 31 + b as u64) % 1_000_000_007 }
            let r: Result<[Token; 3], Vec<Token>> = list.try_into();
            sum += match r { Ok([a, Token::Open, _]) => format!("{a:?}").len() as u64, Ok([.., z]) => format!("{z:?}").len() as u64, Err(v) => v.len() as u64 };
        }
        println!("{seed}: {sum}");
    }
}
