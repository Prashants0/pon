//! Backtracking: a sudoku solver, n queens, permutations and a word square.
use std::collections::HashSet;
use std::fmt;
use std::ops::ControlFlow;
use std::process::ExitCode;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Board { cells: [[u8; 9]; 9] }
#[derive(Debug)]
enum BoardError { Length(usize), Cell { row: usize, col: usize, found: char }, Clash(u8) }

impl TryFrom<&str> for Board {
    type Error = BoardError;
    fn try_from(text: &str) -> Result<Self, BoardError> {
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let list: [char; 81] = chars.try_into().map_err(|v: Vec<char>| BoardError::Length(v.len()))?;
        let mut cells = [[0; 9]; 9];
        for (i, &c) in list.iter().enumerate() {
            let (row, col) = (i / 9, i % 9);
            cells[row][col] = match c { '.' => 0, '1'..='9' => c as u8 - b'0', found => return Err(BoardError::Cell { row, col, found }) };
        }
        let b = Board { cells };
        for (r, row) in cells.iter().enumerate() {
            for (c, &d) in row.iter().enumerate().filter(|(_, d)| **d != 0) {
                let mut other = b;
                other.cells[r][c] = 0;
                if other.free(r, c) & 1 << d == 0 { return Err(BoardError::Clash(d)) }
            }
        }
        Ok(b)
    }
}
impl Board {
    fn free(&self, r: usize, c: usize) -> u16 {
        let mut used = 0u16;
        for i in 0..9 {
            used |= 1 << self.cells[r][i] | 1 << self.cells[i][c] | 1 << self.cells[r / 3 * 3 + i / 3][c / 3 * 3 + i % 3];
        }
        !used & 0b11_1111_1110
    }
    fn solve(&mut self, steps: &mut u32) -> bool {
        let next = (0..81).map(|i| (i / 9, i % 9)).filter(|&(r, c)| self.cells[r][c] == 0).map(|(r, c)| (self.free(r, c), r, c)).min_by_key(|(f, ..)| f.count_ones());
        let Some((free, r, c)) = next else { return true };
        *steps += 1;
        for d in (1..=9).filter(|d| free >> d & 1 == 1) {
            self.cells[r][c] = d;
            if self.solve(steps) { return true }
        }
        self.cells[r][c] = 0;
        false
    }
}
impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (r, row) in self.cells.iter().enumerate() {
            if r % 3 == 0 && r > 0 { writeln!(f, "------+-------+------")?; }
            let parts: Vec<String> = row.chunks(3).map(|c| c.iter().map(|d| if *d == 0 { ".".into() } else { d.to_string() }).collect::<Vec<String>>().join(" ")).collect();
            writeln!(f, "{}", parts.join(" | "))?;
        }
        Ok(())
    }
}

fn queens(n: usize, visit: &mut impl FnMut(&[usize]) -> ControlFlow<()>) -> ControlFlow<()> {
    fn place(n: usize, rows: &mut Vec<usize>, visit: &mut impl FnMut(&[usize]) -> ControlFlow<()>) -> ControlFlow<()> {
        if rows.len() == n { return visit(rows) }
        for c in 0..n {
            if rows.iter().rev().zip(1..).all(|(&q, d)| q != c && q.abs_diff(c) != d) {
                rows.push(c);
                place(n, rows, visit)?;
                rows.pop();
            }
        }
        ControlFlow::Continue(())
    }
    place(n, &mut Vec::with_capacity(n), visit)
}

fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    match items {
        [] => vec![vec![]],
        _ => (0..items.len()).flat_map(|i| { let mut rest = items.to_vec(); let x = rest.remove(i); permutations(&rest).into_iter().map(move |mut p| { p.insert(0, x.clone()); p }) }).collect(),
    }
}

fn word_square<'w>(words: &[&'w str], square: &mut Vec<&'w str>) -> bool {
    let n = square.len();
    if n == words[0].len() { return true }
    let prefix: Vec<u8> = square.iter().map(|w| w.as_bytes()[n]).collect();
    words.iter().any(|w| { if square.contains(w) || !w.as_bytes().starts_with(&prefix) { return false } square.push(w); word_square(words, square) || { square.pop(); false } })
}

const PUZZLE: &str = "53..7.... 6..195... .98....6. 8...6...3 4..8.3..1 7...2...6 .6....28. ...419..5 ....8..79";

fn main() -> ExitCode {
    let mut b = match Board::try_from(PUZZLE) { Ok(b) => b, Err(e) => { eprintln!("{e:?}"); return ExitCode::FAILURE } };
    let mut steps = 0;
    println!("{}\n{b}{steps} steps", b.solve(&mut steps));
    for bad in ["12", &PUZZLE.replacen("53", "5x", 1), &PUZZLE.replacen("53", "55", 1)] { println!("{:?}", Board::try_from(bad).err()); }
    let mut count = 0;
    let _ = queens(6, &mut |q| { count += 1; println!("{q:?}"); ControlFlow::Continue(()) });
    let mut first = None;
    let stopped = queens(8, &mut |q| { first = Some(q.to_vec()); ControlFlow::Break(()) });
    println!("{count} {first:?} {}", stopped.is_break());
    let all = permutations(&["a", "b", "c", "d"]);
    println!("{} {:?} {}", all.len(), all[9].concat(), all.iter().collect::<HashSet<_>>().len());
    let mut square = vec![];
    if word_square(&["ball", "area", "lead", "lady", "wall", "able"], &mut square) { println!("{}", square.join("\n")); }
    ExitCode::from(3)
}
