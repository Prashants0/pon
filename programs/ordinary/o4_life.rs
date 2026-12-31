// Cellular automata on a generic grid: the grid knows its neighbours, a rule trait says what a cell becomes.
use std::fmt;
use std::ops::{Index, IndexMut};

#[derive(Clone, PartialEq)]
struct Grid<T> {
    width: usize,
    height: usize,
    cells: Vec<T>,
    wraps: bool,
}

impl<T: Clone + Default> Grid<T> {
    fn new(width: usize, height: usize, wraps: bool) -> Self {
        Grid { width, height, cells: vec![T::default(); width * height], wraps }
    }
}

impl<T> Grid<T> {
    fn from_text(text: &str, wraps: bool, cell: impl Fn(char) -> T) -> Self {
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let mut cells = Vec::with_capacity(width * lines.len());
        for line in &lines {
            let before = cells.len();
            cells.extend(line.chars().map(&cell));
            cells.extend((cells.len() - before..width).map(|_| cell(' ')));
        }
        Grid { width, height: lines.len(), cells, wraps }
    }
    fn positions(&self) -> impl Iterator<Item = (usize, usize)> + use<T> {
        let (w, h) = (self.width, self.height);
        (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
    }
    fn neighbours(&self, (x, y): (usize, usize)) -> impl Iterator<Item = &T> + '_ {
        const AROUND: [(isize, isize); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
        AROUND.iter().filter_map(move |&(dx, dy)| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            let (w, h) = (self.width as isize, self.height as isize);
            if self.wraps {
                Some(&self[(nx.rem_euclid(w) as usize, ny.rem_euclid(h) as usize)])
            } else if (0..w).contains(&nx) && (0..h).contains(&ny) {
                Some(&self[(nx as usize, ny as usize)])
            } else {
                None
            }
        })
    }
    fn rows(&self) -> std::slice::Chunks<'_, T> {
        self.cells.chunks(self.width.max(1))
    }
    fn map<U>(&self, f: impl Fn(&T) -> U) -> Grid<U> {
        Grid { width: self.width, height: self.height, cells: self.cells.iter().map(f).collect(), wraps: self.wraps }
    }
}

impl<T> Index<(usize, usize)> for Grid<T> {
    type Output = T;
    fn index(&self, (x, y): (usize, usize)) -> &T {
        assert!(x < self.width && y < self.height, "({x}, {y}) is outside the grid");
        &self.cells[y * self.width + x]
    }
}

impl<T> IndexMut<(usize, usize)> for Grid<T> {
    fn index_mut(&mut self, (x, y): (usize, usize)) -> &mut T {
        &mut self.cells[y * self.width + x]
    }
}

trait Rule {
    type Cell: Clone + PartialEq;
    fn next<'a>(&self, cell: &Self::Cell, around: impl Iterator<Item = &'a Self::Cell>) -> Self::Cell
    where
        Self::Cell: 'a;
    fn show(cell: &Self::Cell) -> char;
}

fn step<R: Rule>(rule: &R, grid: &Grid<R::Cell>) -> Grid<R::Cell> {
    Grid { width: grid.width, height: grid.height, wraps: grid.wraps, cells: grid.positions().map(|p| rule.next(&grid[p], grid.neighbours(p))).collect() }
}

struct Shown<'a, R: Rule>(&'a Grid<R::Cell>);

impl<R: Rule> fmt::Display for Shown<'_, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in self.0.rows() {
            writeln!(f, "{}", row.iter().map(R::show).collect::<String>())?;
        }
        Ok(())
    }
}

/// Born with some counts of living neighbours, stays alive with others: "B3/S23" is the well-known one.
struct LifeLike {
    born: [bool; 9],
    stays: [bool; 9],
}

impl LifeLike {
    fn parse(text: &str) -> Option<LifeLike> {
        let (b, s) = text.split_once('/')?;
        let digits = |part: &str, letter: char| -> Option<[bool; 9]> {
            let mut set = [false; 9];
            for c in part.strip_prefix(letter)?.chars() {
                set[c.to_digit(9)? as usize] = true;
            }
            Some(set)
        };
        Some(LifeLike { born: digits(b, 'B')?, stays: digits(s, 'S')? })
    }
}

impl Rule for LifeLike {
    type Cell = bool;
    fn next<'a>(&self, cell: &bool, around: impl Iterator<Item = &'a bool>) -> bool {
        let alive = around.filter(|c| **c).count();
        if *cell { self.stays[alive] } else { self.born[alive] }
    }
    fn show(cell: &bool) -> char {
        if *cell { '#' } else { '.' }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Forest {
    #[default]
    Empty,
    Tree(u8),
    Fire,
    Ash,
}

struct Wildfire;

impl Rule for Wildfire {
    type Cell = Forest;
    fn next<'a>(&self, cell: &Forest, mut around: impl Iterator<Item = &'a Forest>) -> Forest {
        match *cell {
            Forest::Tree(age) if around.any(|c| *c == Forest::Fire) => if age >= 1 { Forest::Fire } else { Forest::Tree(age) },
            Forest::Tree(age) => Forest::Tree(age.saturating_add(1).min(9)),
            Forest::Fire => Forest::Ash,
            Forest::Ash => Forest::Empty,
            Forest::Empty => if around.filter(|c| matches!(c, Forest::Tree(a) if *a >= 3)).count() >= 2 { Forest::Tree(0) } else { Forest::Empty },
        }
    }
    fn show(cell: &Forest) -> char {
        match cell {
            Forest::Empty => ' ',
            Forest::Tree(age) => char::from_digit(*age as u32, 10).unwrap_or('T'),
            Forest::Fire => '*',
            Forest::Ash => '~',
        }
    }
}

fn run<R: Rule>(rule: &R, mut grid: Grid<R::Cell>, most: usize) -> (usize, Option<usize>, Grid<R::Cell>) {
    let mut seen: Vec<Grid<R::Cell>> = vec![grid.clone()];
    for n in 1..=most {
        grid = step(rule, &grid);
        if let Some(earlier) = seen.iter().position(|g| *g == grid) {
            return (n, Some(n - earlier), grid);
        }
        seen.push(grid.clone());
    }
    (most, None, grid)
}

fn main() {
    let life = LifeLike::parse("B3/S23").unwrap();
    let glider = Grid::from_text(".#......\n..#.....\n###.....\n........\n........\n........", true, |c| c == '#');
    let mut g = glider.clone();
    for n in 0..3 {
        println!("glider after {} steps, {} alive:\n{}", n * 2, g.cells.iter().filter(|c| **c).count(), Shown::<LifeLike>(&g));
        g = step(&life, &step(&life, &g));
    }
    let (steps, period, _) = run(&life, glider.clone(), 100);
    println!("on a wrapping board the glider comes back after {steps} steps, period {period:?}");
    let walled = Grid { wraps: false, ..glider };
    let (steps, period, end) = run(&life, walled, 100);
    println!("with walls: {steps} steps, period {period:?}\n{}", Shown::<LifeLike>(&end));
    for (name, text) in [("blinker", ".....\n..#..\n..#..\n..#..\n....."), ("toad", "......\n..###.\n.###..\n......"), ("block", "....\n.##.\n.##.\n...."), ("lonely", "...\n.#.\n...")] {
        let (steps, period, end) = run(&life, Grid::from_text(text, false, |c| c == '#'), 50);
        println!("{name}: repeats after {steps} with period {period:?}, {} alive", end.cells.iter().filter(|c| **c).count());
    }
    let seeds = LifeLike::parse("B2/S").unwrap();
    let mut s = Grid::from_text(".......\n...#...\n...#...\n.......", false, |c| c == '#');
    for _ in 0..3 {
        s = step(&seeds, &s);
    }
    print!("seeds after 3:\n{}", Shown::<LifeLike>(&s));
    println!("{:?} {:?} {:?}", LifeLike::parse("B3S23").is_some(), LifeLike::parse("B9/S").is_some(), LifeLike::parse("B36/S23").map(|r| r.born));

    let mut forest = Grid::from_text("5555555555\n5555 55555\n555  55555\n5555555555\n1111111111", false, |c| c.to_digit(10).map_or(Forest::Empty, |d| Forest::Tree(d as u8)));
    forest[(0, 0)] = Forest::Fire;
    for n in 0..=12 {
        if n % 3 == 0 {
            let burning = forest.positions().filter(|&p| forest[p] == Forest::Fire).count();
            println!("forest at {n}, {burning} burning:\n{}", Shown::<Wildfire>(&forest).to_string().trim_end_matches('\n').replace('\n', "|\n") + "|");
        }
        forest = step(&Wildfire, &forest);
    }
    let ages = forest.map(|c| if let Forest::Tree(a) = c { *a as u32 } else { 0 });
    println!("ages sum {}, rows {:?}", ages.cells.iter().sum::<u32>(), ages.rows().map(|r| r.iter().sum::<u32>()).collect::<Vec<_>>());
    let blank: Grid<Forest> = Grid::new(3, 2, true);
    println!("{:?} {}", blank.cells, blank.neighbours((0, 0)).count());
}
