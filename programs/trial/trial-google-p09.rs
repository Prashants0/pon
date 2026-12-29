use std::collections::HashMap;

const WIDTH: usize = 6;
const HEIGHT: usize = 6;
const MAX_GENS: usize = 80;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Board {
    cells: [[bool; WIDTH]; HEIGHT],
}

impl Board {
    fn from_pattern(rows: &[&str]) -> Self {
        let mut cells = [[false; WIDTH]; HEIGHT];
        for (r, row) in rows.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                cells[r][c] = ch == '#';
            }
        }
        Self { cells }
    }

    fn neighbors(&self, r: usize, c: usize) -> u8 {
        let mut count = 0;
        for dr in [-1isize, 0, 1] {
            for dc in [-1isize, 0, 1] {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && nr < HEIGHT as isize && nc >= 0 && nc < WIDTH as isize {
                    if self.cells[nr as usize][nc as usize] {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    fn step(&self) -> Self {
        let mut next = [[false; WIDTH]; HEIGHT];
        for r in 0..HEIGHT {
            for c in 0..WIDTH {
                let n = self.neighbors(r, c);
                next[r][c] = matches!((self.cells[r][c], n), (true, 2 | 3) | (false, 3));
            }
        }
        Self { cells: next }
    }

    fn alive(&self) -> usize {
        self.cells.iter().flatten().filter(|&&v| v).count()
    }

    fn row_str(&self, r: usize) -> String {
        self.cells[r]
            .iter()
            .map(|&alive| if alive { '#' } else { '.' })
            .collect()
    }
}

fn print_strip(snapshots: &[(usize, Board)]) {
    for (gen_num, board) in snapshots {
        print!("Gen {:<2} ({:>2})  ", gen_num, board.alive());
    }
    println!();
    for r in 0..HEIGHT {
        for (_, board) in snapshots {
            print!("{}       ", board.row_str(r));
        }
        println!();
    }
}

fn main() {
    let seed = Board::from_pattern(&[
        "......",
        "..##..",
        ".##...",
        "..#...",
        "......",
        "......",
    ]);

    let mut seen: HashMap<Board, usize> = HashMap::new();
    let mut history: Vec<(usize, Board)> = Vec::new();
    let mut current = seed;
    let mut cycle_info: Option<(usize, usize)> = None;

    for gen_num in 0..=MAX_GENS {
        if let Some(&first_gen) = seen.get(&current) {
            history.push((gen_num, current.clone()));
            cycle_info = Some((first_gen, gen_num));
            break;
        }
        seen.insert(current.clone(), gen_num);
        history.push((gen_num, current.clone()));
        current = current.step();
    }

    println!("Game of Life ({WIDTH}x{HEIGHT} board, bounded):");
    let shown: Vec<(usize, Board)> = if history.len() <= 8 {
        history.clone()
    } else {
        let last = history.len() - 1;
        let indices = [0, 1, 2, 3, last - 3, last - 2, last - 1, last];
        indices.into_iter().map(|i| history[i].clone()).collect()
    };

    for chunk in shown.chunks(4) {
        println!();
        print_strip(chunk);
    }

    println!();
    match cycle_info {
        Some((first, repeat)) => {
            let period = repeat - first;
            let kind = if period == 1 { "still life" } else { "oscillator" };
            println!(
                "Repeat detected: generation {repeat} matches generation {first} (period {period}, {kind})."
            );
        }
        None => println!("No repeat found within {MAX_GENS} generations."),
    }
}
