//! Conway's Game of Life on a small board whose edges wrap around.

use std::collections::HashMap;
use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Board {
    width: usize,
    height: usize,
    cells: Vec<bool>,
}

impl Board {
    /// Reads a picture in which '#' is a living cell.
    fn parse(picture: &[&str]) -> Self {
        let width = picture.first().map_or(0, |row| row.len());
        assert!(picture.iter().all(|row| row.len() == width), "all rows need the same length");
        Self {
            width,
            height: picture.len(),
            cells: picture.iter().flat_map(|row| row.bytes().map(|b| b == b'#')).collect(),
        }
    }

    fn living_neighbours(&self, x: usize, y: usize) -> usize {
        let (w, h) = (self.width, self.height);
        let mut count = 0;
        for dy in [h - 1, 0, 1] {
            for dx in [w - 1, 0, 1] {
                if (dx, dy) != (0, 0) {
                    count += usize::from(self.cells[(y + dy) % h * w + (x + dx) % w]);
                }
            }
        }
        count
    }

    fn next(&self) -> Self {
        let cells = (0..self.cells.len())
            .map(|i| {
                let alive = self.cells[i];
                matches!(
                    (alive, self.living_neighbours(i % self.width, i / self.width)),
                    (true, 2) | (_, 3)
                )
            })
            .collect();
        Self { cells, ..*self }
    }

    fn population(&self) -> usize {
        self.cells.iter().filter(|&&alive| alive).count()
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, row) in self.cells.chunks(self.width).enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            let line: String = row.iter().map(|&alive| if alive { '#' } else { '.' }).collect();
            write!(f, "  {line}")?;
        }
        Ok(())
    }
}

enum Outcome {
    DiesOut { generation: usize },
    Repeats { first: usize, period: usize },
    Undecided,
}

/// Runs until a board appears for the second time, or the limit is reached.
fn run(start: &Board, limit: usize) -> (Outcome, Vec<usize>) {
    let mut seen: HashMap<Board, usize> = HashMap::new();
    let mut populations = Vec::new();
    let mut board = start.clone();
    for generation in 0..=limit {
        populations.push(board.population());
        if board.population() == 0 {
            return (Outcome::DiesOut { generation }, populations);
        }
        if let Some(&first) = seen.get(&board) {
            return (Outcome::Repeats { first, period: generation - first }, populations);
        }
        let next = board.next();
        seen.insert(std::mem::replace(&mut board, next), generation);
    }
    (Outcome::Undecided, populations)
}

fn main() {
    let glider = Board::parse(&[
        ".#......", "..#.....", "###.....", "........", "........", "........", "........",
    ]);
    println!("Glider, generations 0, 2 and 4:");
    let generations: Vec<Board> =
        std::iter::successors(Some(glider.clone()), |b| Some(b.next())).step_by(2).take(3).collect();
    for (i, board) in generations.iter().enumerate() {
        println!("{board}");
        if i + 1 < generations.len() {
            println!();
        }
    }

    let patterns = [
        ("glider", glider),
        ("blinker", Board::parse(&[".....", "..#..", "..#..", "..#..", "....."])),
        ("block", Board::parse(&["....", ".##.", ".##.", "...."])),
        ("pair", Board::parse(&[".....", ".##..", ".....", "....."])),
        (
            "r-pentomino",
            Board::parse(&[
                "..........", "..........", "..........", "....##....", "...##.....", "....#.....",
                "..........", "..........", "..........",
            ]),
        ),
    ];

    println!("\nLong runs:");
    for (name, board) in &patterns {
        let (outcome, populations) = run(board, 500);
        let peak = populations.iter().max().copied().unwrap_or(0);
        let verdict = match outcome {
            Outcome::DiesOut { generation } => format!("dies out in generation {generation}"),
            Outcome::Repeats { period: 1, first } => format!("stands still from generation {first}"),
            Outcome::Repeats { first, period } => {
                format!("repeats every {period} generations from generation {first}")
            }
            Outcome::Undecided => "no repeat found".to_string(),
        };
        println!("  {name:<12} peak {peak:>2} cells, {verdict}");
    }
}
