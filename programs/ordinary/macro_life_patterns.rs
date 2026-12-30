//! A game of life with patterns as macros, debug checks and platform code.
use std::collections::HashSet;
use std::env;

type Cell = (i32, i32);

macro_rules! pattern {
    ($($row:literal)+) => {{
        let mut cells = HashSet::new();
        let mut y = 0;
        $(
            for (x, c) in $row.bytes().enumerate() { if c != b'.' { cells.insert((x as i32, y)); } }
            y += 1;
        )+
        let _ = y;
        World { cells, age: 0 }
    }};
}
macro_rules! neighbours {
    (($x:expr, $y:expr) $(($dx:literal, $dy:literal))*) => { [$(($x + $dx, $y + $dy)),*] };
}
macro_rules! invariant {
    ($($t:tt)*) => { #[cfg(debug_assertions)] { assert!($($t)*); } };
}
macro_rules! cfg_if {
    (if #[cfg($m:meta)] { $($a:item)* } else { $($b:item)* }) => {
        $(#[cfg($m)] $a)*
        $(#[cfg(not($m))] $b)*
    };
}
cfg_if! {
    if #[cfg(windows)] {
        const NEWLINE: &str = "\r\n";
        fn system() -> &'static str { "windows" }
    } else {
        const NEWLINE: &str = "\n";
        fn system() -> &'static str { "unix" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct World { cells: HashSet<Cell>, age: u32 }

impl World {
    fn around((x, y): Cell) -> [Cell; 8] {
        neighbours!((x, y) (-1, -1) (0, -1) (1, -1) (-1, 0) (1, 0) (-1, 1) (0, 1) (1, 1))
    }
    fn lives(&self, c: Cell) -> bool {
        let n = Self::around(c).iter().filter(|c| self.cells.contains(c)).count();
        n == 3 || n == 2 && self.cells.contains(&c)
    }
    fn next(&self) -> World {
        let near: HashSet<Cell> = self.cells.iter().flat_map(|&c| Self::around(c)).chain(self.cells.iter().copied()).collect();
        let next = World { cells: near.into_iter().filter(|&c| self.lives(c)).collect(), age: self.age + 1 };
        invariant!(next.cells.len() <= self.cells.len() * 9, "too many: {}", next.cells.len());
        next
    }
    fn bounds(&self) -> Option<(Cell, Cell)> {
        macro_rules! edge { ($i:tt, $f:ident) => { self.cells.iter().map(|c| c.$i).$f()? }; }
        Some(((edge!(0, min), edge!(1, min)), (edge!(0, max), edge!(1, max))))
    }
    fn show(&self) -> String {
        let Some(((x0, y0), (x1, y1))) = self.bounds() else { return "(empty)".to_string() };
        (y0..=y1).map(|y| (x0..=x1).map(|x| if self.cells.contains(&(x, y)) { '#' } else { '.' }).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
}

fn find_period(w: &World, most: usize) -> Option<usize> {
    let mut seen = vec![w.cells.clone()];
    let mut now = w.clone();
    for _ in 0..most {
        now = now.next();
        if let Some(i) = seen.iter().position(|s| *s == now.cells) { return Some(seen.len() - i); }
        seen.push(now.cells.clone());
    }
    None
}

fn main() {
    let glider = pattern! { ".#." "..#" "###" };
    let mut w = glider.clone();
    for _ in 0..4 { w = w.next(); }
    println!("{}\nafter {} at {:?}", w.show(), w.age, w.bounds());
    let shifted: HashSet<Cell> = glider.cells.iter().map(|&(x, y)| (x + 1, y + 1)).collect();
    println!("{}", shifted == w.cells);
    for (name, world) in [("blinker", pattern!("###")), ("block", pattern!("##" "##")), ("toad", pattern!(".###" "###.")), ("one", pattern!("#")), ("pentomino", pattern!(".##" "##." ".#."))] {
        println!("{name}: {:?}", find_period(&world, 40));
    }
    println!("{}", pattern!["#"].next().show());
    println!("{} {:?}", system(), NEWLINE);
    println!("{:?} {}", env::args().skip(1).next(), option_env!("SURELY_NOT_SET_ANYWHERE").is_none());
    dbg!(w.cells.len());
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! period { ($($name:ident $n:expr => $($row:literal)+;)*) => { $(#[test] fn $name() { assert_eq!(find_period(&pattern!($($row)+), 20), $n); })* }; }
    period! {
        blinker Some(2) => "###";
        beehive Some(1) => ".##." "#..#" ".##.";
        glider None => ".#." "..#" "###";
    }
}
