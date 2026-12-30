//! `unwrap` and the like on a Result that nobody owns: what is in it goes away when they panic.
use std::panic::catch_unwind; use std::rc::Rc; use std::sync::mpsc;
#[derive(Debug, Clone, PartialEq)] struct E(i32); impl Drop for E { fn drop(&mut self) { println!("  drop {}", self.0) } }
struct Def; impl Default for Def { fn default() -> Self { panic!("no default") } }
#[derive(Debug)] struct P(E, String, E);
fn err(i: i32) -> Result<i32, E> { Err(E(i)) }
fn ok(i: i32) -> Result<E, i32> { Ok(E(i)) }
fn both(i: i32) -> Result<E, E> { if i > 0 { Ok(E(i)) } else { Err(E(i)) } }
fn boom() -> String { panic!("in the argument") }
fn go(k: i32) {
    let _outer = E(100);
    match k {
        0 => { err(1).unwrap(); }
        1 => { err(2).expect("e"); }
        2 => { ok(3).unwrap_err(); }
        3 => { ok(4).expect_err("e"); }
        4 => { let r = err(5); r.unwrap(); }
        5 => { both(-6).unwrap(); }
        6 => { both(7).unwrap_err(); }
        7 => { Err::<i32, P>(P(E(8), "s".into(), E(9))).unwrap(); }
        8 => { let e = P(E(10), "s".into(), E(11)); Err::<i32, E>(e.2).unwrap(); }
        9 => { Err::<Def, E>(E(12)).unwrap_or_default(); }
        10 => { err(13).expect(&boom()); }
        11 => { let a = Rc::new(E(14)); let _b = a.clone(); Rc::try_unwrap(a).unwrap(); }
        12 => { let (tx, rx) = mpsc::channel(); drop(rx); tx.send(E(15)).unwrap(); }
        13 => { let c = std::cell::OnceCell::new(); c.set(E(16)).unwrap(); c.set(E(17)).unwrap(); }
        14 => { let v = vec![E(18), E(19)]; let _a: [E; 3] = v.try_into().unwrap(); }
        15 => { let b = Box::new(err(20)); (*b).unwrap(); }
        16 => { println!("{}", ok(21).map(|e| e.0).unwrap() + err(22).unwrap()); }
        17 => { both(23).and(both(-24)).unwrap(); }
        18 => { let x = Some(E(25)); x.xor(Some(E(26))).unwrap(); }
        19 => { for i in 0..3 { if i == 1 { err(i).unwrap(); } both(i + 30).unwrap(); } }
        _ => { let v: Vec<E> = vec![E(27)]; v.iter().map(|e| if e.0 > 1 { Err(e.clone()) } else { Ok(1) }).next().unwrap().unwrap(); }
    }
}
fn main() { for k in 0..=20 { println!("{k}"); println!("  {}", catch_unwind(move || go(k)).is_err()) } }
