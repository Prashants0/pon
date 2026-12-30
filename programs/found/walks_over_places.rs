// `while let Some(p) = at`, where the end of each turn says whether there is another: the order of what is printed and dropped,
// ways out of two loops, loops that begin with `None`, and places that are looked at after the loop.
#[derive(Clone, Copy, PartialEq, Debug)] struct Place(u8);
#[derive(Clone, Copy, PartialEq, Debug)] enum Step { Stay, To(Place), Jump { over: Place, to: Place }, Out }
struct Loud(&'static str, u8);
impl Drop for Loud { fn drop(&mut self) { print!("-{}{} ", self.0, self.1) } }
fn next(p: Place, (dx, dy): (i8, i8)) -> Option<Place> {
    let (x, y) = ((p.0 & 7) as i8 + dx, (p.0 >> 3) as i8 + dy);
    if (0..8).contains(&x) && (0..8).contains(&y) { Some(Place((y * 8 + x) as u8)) } else { None }
}
fn told(p: Place, d: (i8, i8)) -> Option<Place> { print!("?{} ", p.0); let n = next(p, d); if n.is_none() { print!("! ") } n }
fn ray(board: &[u8; 64], from: Place, d: (i8, i8)) -> (u32, Option<Place>) {
    let (mut n, mut at) = (0, next(from, d));
    while let Some(p) = at { if board[p.0 as usize] > 0 { return (n, at) } n += 1; at = next(p, d); }
    (n, at)
}
fn drops(from: Place, d: (i8, i8), stop: u8) -> u32 {
    let (mut turns, mut at) = (0, told(from, d));
    while let Some(p) = at {
        let _a = Loud("a", p.0);
        turns += 1;
        if p.0 == stop { print!("stop "); break }
        if p.0 % 5 == 0 { at = told(p, (d.0, 0)).filter(|q| *q != p); continue }
        let _b = Loud("b", p.0);
        at = told(p, d);
    }
    println!("| {turns} {at:?}");
    turns
}
fn nested(board: &[u8; 64], ds: &[(i8, i8)]) -> Vec<(u8, u8)> {
    let (mut out, mut row) = (vec![], Some(Place(0)));
    'rows: while let Some(r) = row {
        let mut at = Some(r);
        while let Some(p) = at {
            for &d in ds {
                let mut far = next(p, d);
                while let Some(q) = far {
                    match board[q.0 as usize] { 0 => far = next(q, d), 1 => { out.push((p.0, q.0)); far = None } 2 => { row = next(r, (0, 2)); continue 'rows } 3 => break, _ => break 'rows }
                }
            }
            at = next(p, (3, 0));
        }
        row = next(r, (0, 1));
    }
    out.push((row.map_or(99, |r| r.0), at_end(row)));
    out
}
fn at_end(p: Option<Place>) -> u8 { if let Some(Place(n)) = p { n / 8 } else { 77 } }
fn steps(mut s: Step, seed: u32) -> (Step, u32) {
    let (mut n, mut r) = (0, seed);
    while let Step::To(p) | Step::Jump { to: p, .. } = s {
        r = r.wrapping_mul(1103515245).wrapping_add(12345); n += 1;
        let d = [(1, 0), (0, 1), (-1, 0), (1, 1), (0, -1)][(r >> 16) as usize % 5];
        s = match (next(p, d), r >> 20 & 7) { (Some(_), 0) if n > 9 => Step::Stay, (Some(q), 1..=3) => Step::Jump { over: p, to: q }, (Some(q), _) => Step::To(q), (None, _) => Step::Out };
    }
    (s, n)
}
fn main() {
    let mut board = [0u8; 64];
    for (i, v) in [(5, 1), (23, 1), (30, 2), (44, 3), (58, 1), (63, 4)] { board[i] = v }
    for d in [(1, 0), (0, 1), (1, 1), (-1, 0), (0, -1), (-1, 1), (2, -1)] { let sum: Vec<_> = (0..64).step_by(9).map(|p| ray(&board, Place(p), d)).collect(); println!("{d:?} {sum:?}") }
    println!("{}", drops(Place(0), (1, 1), 27) + drops(Place(8), (1, 0), 99) + drops(Place(63), (1, 0), 0) + drops(Place(3), (0, 1), 99));
    println!("{:?}", nested(&board, &[(1, 0), (0, 1)])); println!("{:?}", nested(&board, &[(1, 1), (-1, 0)])); board[63] = 0; board[30] = 0; println!("{:?}", nested(&board, &[(1, 1), (0, 1)]));
    for seed in 0..12 { println!("{:?}", steps(Step::To(Place(27)), seed)) } println!("{:?} {:?}", steps(Step::Stay, 1), steps(Step::Out, 1));
}
