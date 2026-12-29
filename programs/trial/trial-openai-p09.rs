use std::collections::BTreeMap;

const ROWS: usize = 6;
const COLS: usize = 10;
type Board = [[bool; COLS]; ROWS];

fn neighbors(board: &Board, row: usize, col: usize) -> usize {
    let mut count = 0;
    for r in row.saturating_sub(1)..=(row + 1).min(ROWS - 1) {
        for c in col.saturating_sub(1)..=(col + 1).min(COLS - 1) {
            if (r, c) != (row, col) && board[r][c] {
                count += 1;
            }
        }
    }
    count
}

fn advance(board: &Board) -> Board {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| match neighbors(board, r, c) {
            2 => board[r][c],
            3 => true,
            _ => false,
        })
    })
}

fn display(board: &Board, generation: usize) {
    let population = board.iter().flatten().filter(|&&alive| alive).count();
    println!("Generation {generation}, {population} alive");
    for row in board {
        let line: String = row
            .iter()
            .map(|&alive| if alive { '#' } else { '.' })
            .collect();
        println!("{line}");
    }
}

fn main() {
    let mut board = [[false; COLS]; ROWS];
    for (r, c) in [
        (2, 1),
        (2, 2),
        (2, 3),
        (1, 6),
        (1, 7),
        (2, 6),
        (2, 7),
        (5, 9),
    ] {
        board[r][c] = true;
    }

    let mut seen = BTreeMap::new();
    for generation in 0..5 {
        display(&board, generation);
        if let Some(first) = seen.insert(board, generation) {
            println!("Repeats generation {first}, period {}", generation - first);
            let period = generation - first;
            let mut check = board;
            for _ in 0..period {
                check = advance(&check);
            }
            assert_eq!(check, board);
            println!("Confirmed after another {period} steps");
            return;
        }
        board = advance(&board);
    }
    println!("No repeat observed");
}
