// A table of mixed cells beside plain lists: the lengths of the lists are read again after each write of a small number, or not.
#[derive(Clone, Copy)] enum Cell { Text(&'static str), Num(f64), Flag(bool), Ref(usize), Empty }
struct Sheet { cells: Vec<Cell>, out: Vec<f64>, seen: Vec<bool>, hits: usize }
#[inline(never)] fn pass(s: &mut Sheet) -> f64 {
    let mut sum = 0.0;
    for i in 0..s.cells.len() {
        let x = match s.cells[i] { Cell::Text(t) => t.len() as f64, Cell::Num(x) => x, Cell::Flag(b) => { s.hits += b as usize; b as u8 as f64 } Cell::Ref(k) => { if let Cell::Num(x) = s.cells[k] { x } else { 0.0 } } Cell::Empty => 0.0 };
        s.out[i] = x; s.seen[i] = x > 1.0; sum += x;
        if i % 7 == 0 { s.cells[i] = match s.cells[i] { Cell::Flag(b) => Cell::Flag(!b), Cell::Num(x) => Cell::Num(x * 0.5 + 1.0), c => c } }
    }
    sum
}
fn main() {
    let mut s = Sheet { cells: Vec::new(), out: vec![0.0; 20000], seen: vec![false; 20000], hits: 0 };
    for i in 0..20000usize { s.cells.push(match i * 2654435761 % 97 % 5 { 0 => Cell::Text("abc"), 1 => Cell::Num(i as f64), 2 => Cell::Flag(i % 2 == 0), 3 => Cell::Ref(i / 2), _ => Cell::Empty }) }
    let mut t = 0.0; for _ in 0..2500 { t += pass(&mut s) }
    println!("{t} {} {}", s.hits, s.seen.iter().filter(|b| **b).count());
}
