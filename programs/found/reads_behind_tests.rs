// What was copied before a write, a call or a drop is used only behind a test after it: it is still what it was before.
use std::cell::{Cell, RefCell};
#[derive(Clone, Copy, Debug, PartialEq)] enum Kind { Pawn, Rook, King }
#[derive(Clone, Copy, Debug, PartialEq)] struct Piece { white: bool, kind: Kind, worth: i64 }
struct Board { at: [Option<Piece>; 8], log: Vec<u32> }
struct Bump<'a>(&'a Cell<Piece>, i64);
impl Drop for Bump<'_> { fn drop(&mut self) { let mut p = self.0.get(); p.worth += self.1; p.white = !p.white; self.0.set(p) } }
impl Board {
    #[inline(never)] fn clear(&mut self, i: usize) { self.at[i] = None; self.log.push(i as u32) }
    fn holds(&self, i: usize, white: bool, kind: Kind) -> bool { self.at[i].is_some_and(|p| p.white == white && p.kind == kind) }
    fn take(&mut self, i: usize, white: bool) -> i64 {
        let p = self.at[i];
        self.at[i] = None;
        match p { Some(p) if p.white == white => if p.kind == Kind::King { p.worth * 2 } else { p.worth }, Some(p) => -p.worth, None => 0 }
    }
    fn called(&mut self, i: usize) -> i64 { let p = self.at[i]; self.clear(i); if let Some(p) = p { if p.white { return p.worth } } self.log.len() as i64 }
    fn swapped(&mut self, i: usize, j: usize) -> i64 { let (a, b) = (self.at[i], self.at[j]); self.at[j] = a; self.at[i] = b; if a.is_some() && b.is_none() { a.unwrap().worth } else if let Some(b) = b { b.worth + 100 } else { 0 } }
    fn sum(&mut self) -> i64 { let mut n = 0; for i in 0..8 { let p = self.at[i]; if let Some(q) = self.at[(i + 1) % 8].as_mut() { q.worth += 1 } if let Some(p) = p { if p.kind != Kind::Pawn { n = n * 3 + p.worth } } } n }
}
#[inline(never)] fn dropped(c: &Cell<Piece>, by: i64) -> i64 { let p = { let _b = Bump(c, by); c.get() }; if p.white { p.worth } else { c.get().worth - p.worth } }
#[inline(never)] fn borrowed(r: &RefCell<Vec<(u8, u64)>>, k: usize) -> u64 { let x = r.borrow()[k]; r.borrow_mut().push((x.0 + 1, 7)); r.borrow_mut()[k].1 = 0; if x.0 == 3 { x.1 } else { r.borrow().len() as u64 } }
#[inline(never)] fn guarded(v: &[(u8, u32)], i: usize) -> u32 { if i < v.len() && v[i].0 == 1 { v[i].1 } else { 0 } }
#[inline(never)] fn swapped_ends(v: &mut [(u8, u32)]) -> u32 { let (a, b) = (v[0], v[v.len() - 1]); let n = v.len(); v[0] = b; v[n - 1] = a; let mut s = 0; for &(k, x) in v.iter() { if k > 0 { s = s * 10 + x } } if a.0 == 1 { s + a.1 } else { s - b.1 } }
fn main() {
    let p = |white, kind, worth| Some(Piece { white, kind, worth });
    let new = || Board { at: [p(true, Kind::Pawn, 1), p(false, Kind::Rook, 5), None, p(true, Kind::King, 90), p(false, Kind::Pawn, 2), None, p(true, Kind::Rook, 6), p(false, Kind::King, 80)], log: vec![] };
    for i in 0..8 { let mut b = new(); println!("{} {} {} {}", b.holds(i, true, Kind::King), b.holds(i, false, Kind::Rook), b.take(i, true), b.at[i].is_none()); let mut b = new(); println!("{} {:?}", b.called(i), b.log); }
    let mut b = new(); for (i, j) in [(0, 2), (2, 0), (3, 3), (5, 2), (1, 7)] { println!("{}", b.swapped(i, j)) } println!("{} {}", b.sum(), b.sum());
    let c = Cell::new(Piece { white: true, kind: Kind::King, worth: 10 }); println!("{} {} {} {:?}", dropped(&c, 5), dropped(&c, 7), dropped(&c, 1), c.get());
    let r = RefCell::new(vec![(3, 11), (4, 12)]); println!("{} {} {} {:?}", borrowed(&r, 0), borrowed(&r, 0), borrowed(&r, 1), r.borrow());
    let mut v = vec![(1, 5), (0, 6), (2, 7)]; println!("{:?} {}", (0..5).map(|i| guarded(&v, i)).collect::<Vec<_>>(), guarded(&v, usize::MAX)); println!("{}", swapped_ends(&mut v)); println!("{} {v:?}", swapped_ends(&mut v.clone()));
}
