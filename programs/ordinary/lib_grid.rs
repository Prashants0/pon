use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::ops::{Add, Index, IndexMut, Not};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
struct P(i32, i32);
impl Add for P { type Output = P; fn add(self, o: P) -> P { P(self.0 + o.0, self.1 + o.1) } }
impl From<(usize, usize)> for P { fn from((x, y): (usize, usize)) -> P { P(x as i32, y as i32) } }
const SIDES: [P; 4] = [P(0, -1), P(1, 0), P(0, 1), P(-1, 0)];
#[derive(Clone, PartialEq, Eq, Hash)]
struct Grid<T> { w: usize, cells: Box<[T]> }
impl<T: Clone> Grid<T> {
    fn filled(w: usize, h: usize, t: T) -> Self { Grid { w, cells: vec![t; w * h].into_boxed_slice() } }
    fn h(&self) -> usize { self.cells.len().checked_div(self.w).unwrap_or(0) }
    fn index_of(&self, P(x, y): P) -> Option<usize> { let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?); (x < self.w && y < self.h()).then_some(y * self.w + x) }
    fn get(&self, p: P) -> Option<&T> { self.cells.get(self.index_of(p)?) }
    fn all(&self) -> impl Iterator<Item = (P, &T)> { self.cells.iter().enumerate().map(|(i, t)| (P::from((i % self.w, i / self.w)), t)) }
    fn rows(&self) -> std::slice::Chunks<'_, T> { self.cells.chunks(self.w) }
    fn turned(&self) -> Self { let h = self.h(); Grid { w: h, cells: (0..self.w).flat_map(|x| (0..h).rev().map(move |y| (x, y))).map(|(x, y)| self.cells[y * self.w + x].clone()).collect() } }
}
impl<T: Clone> Index<P> for Grid<T> { type Output = T; fn index(&self, p: P) -> &T { self.get(p).unwrap_or_else(|| panic!("{p:?} is outside")) } }
impl<T: Clone> IndexMut<P> for Grid<T> { fn index_mut(&mut self, p: P) -> &mut T { let i = self.index_of(p).expect("inside"); &mut self.cells[i] } }
impl<T: Clone + Into<char>> fmt::Display for Grid<T> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, r) in self.rows().enumerate() { if i > 0 { f.write_str("\n")? } f.write_str(&r.iter().cloned().map(Into::into).collect::<String>())? } Ok(()) } }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cell { Dead, Live }
impl Not for Cell { type Output = Cell; fn not(self) -> Cell { match self { Cell::Dead => Cell::Live, Cell::Live => Cell::Dead } } }
impl From<Cell> for char { fn from(c: Cell) -> char { if let Cell::Live = c { '#' } else { '.' } } }
impl std::str::FromStr for Grid<Cell> {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let w = s.lines().next().map(str::len).filter(|w| *w > 0).ok_or("empty")?;
        let cells = s.lines().enumerate().map(|(y, l)| if l.len() == w { Ok(l.char_indices().map(move |(x, c)| match c { '#' => Ok(Cell::Live), '.' => Ok(Cell::Dead), _ => Err(format!("{c:?} at {x},{y}")) })) } else { Err(format!("line {} has {} cells, not {w}", y + 1, l.len())) }).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect::<Result<_, _>>()?;
        Ok(Grid { w, cells })
    }
}
impl Grid<Cell> {
    fn around(&self, P(x, y): P) -> usize { (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).filter(|&d| d != (0, 0)).filter(|(dx, dy)| self[P((x + dx).rem_euclid(self.w as i32), (y + dy).rem_euclid(self.h() as i32))] == Cell::Live).count() }
    fn step(&self) -> Self { Grid { w: self.w, cells: self.all().map(|(p, &c)| match (c, self.around(p)) { (Cell::Live, 2 | 3) | (Cell::Dead, 3) => Cell::Live, _ => Cell::Dead }).collect() } }
    fn period(&self) -> (usize, usize) { let mut seen = HashMap::new(); let mut g = self.clone(); for n in 0.. { if let Some(first) = seen.insert(g.clone(), n) { return (first, n - first) } g = g.step(); } unreachable!() }
}
struct Maze { walls: Grid<char>, start: P, end: P }
impl Maze {
    fn parse(s: &str) -> Option<Maze> { let w = s.find('\n')?; let walls = Grid { w, cells: s.chars().filter(|c| *c != '\n').collect() }; let find = |c| walls.all().find_map(|(p, &x)| (x == c).then_some(p)); let (start, end) = (find('S')?, find('E')?); Some(Maze { walls, start, end }) }
    fn solve(&self) -> Option<Vec<P>> {
        let mut from: HashMap<P, P> = HashMap::new();
        let mut todo = VecDeque::from([self.start]);
        while let Some(p) = todo.pop_front() {
            if p == self.end { let mut path: Vec<P> = std::iter::successors(Some(p), |p| from.get(p).copied().filter(|_| *p != self.start)).collect(); path.reverse(); return Some(path) }
            for q in SIDES.map(|d| p + d) { if matches!(self.walls.get(q), Some(c) if *c != '#') && q != self.start && !from.contains_key(&q) { from.insert(q, p); todo.push_back(q); } }
        }
        None
    }
}
fn regions(g: &Grid<char>) -> Vec<(char, usize, usize)> {
    let mut left: BTreeSet<P> = g.all().map(|(p, _)| p).collect();
    let mut out = vec![];
    while let Some(first) = left.pop_first() { let kind = g[first]; let (mut area, mut fence, mut todo) = (HashSet::from([first]), 0, vec![first]); while let Some(p) = todo.pop() { for q in SIDES.iter().map(|&d| p + d) { if g.get(q) != Some(&kind) { fence += 1 } else if area.insert(q) { left.remove(&q); todo.push(q) } } } out.push((kind, area.len(), fence)); }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)).then_with(|| a.2.cmp(&b.2)));
    out
}
fn spiral(n: usize) -> Grid<u32> { let mut g = Grid::filled(n, n, 0); let (mut p, mut d) = (P(0, 0), 1); for i in 1..=(n * n) as u32 { g[p] = i; if g.get(p + SIDES[d % 4]).is_none_or(|&x| x != 0) { d += 1 } p = p + SIDES[d % 4]; } g }

fn main() {
    let mut g: Grid<Cell> = ".#......\n..#.....\n###.....\n........\n........\n........".parse().unwrap();
    println!("{g}\n"); for _ in 0..4 { g = g.step() } println!("{g}\n{:?} {}", g.period(), g.cells.iter().filter(|c| **c == Cell::Live).count());
    g[P(0, 5)] = !g[P(0, 5)]; println!("{:?}", g.rows().last().map(|r| r.iter().map(|&c| char::from(c)).collect::<String>()));
    for bad in ["", "..\n...", "..\n.x"] { println!("{:?}", bad.parse::<Grid<Cell>>().err()) }
    let m = Maze::parse("S.#.....\n..#.###.\n.##.#...\n....#.#E\n").unwrap(); let path = m.solve().unwrap(); let mut shown = m.walls.clone(); for &p in &path[1..path.len() - 1] { shown[p] = '*' } println!("{shown}\n{} steps, turned:\n{}", path.len() - 1, shown.turned());
    println!("{:?}", Maze::parse("S#E\n").unwrap().solve());
    println!("{:?}", regions(&Grid { w: 5, cells: "AAABBACABBAAACCDDDDC".chars().collect() }));
    let s = spiral(5); for r in s.rows() { println!("{}", r.iter().map(|n| format!("{n:3}")).collect::<String>()) } println!("{}", (0..5).map(|i| s[P(i, i)]).sum::<u32>());
}
