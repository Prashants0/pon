use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

type Pos = (usize, usize);

fn heuristic(a: Pos, b: Pos) -> usize {
    a.0.abs_diff(b.0) + a.1.abs_diff(b.1)
}

fn astar(grid: &[Vec<u8>], start: Pos, goal: Pos) -> Option<Vec<Pos>> {
    let rows = grid.len();
    let cols = grid[0].len();
    let mut g_score: HashMap<Pos, usize> = HashMap::new();
    let mut came_from: HashMap<Pos, Pos> = HashMap::new();
    let mut open = BinaryHeap::new();

    g_score.insert(start, 0);
    open.push(Reverse((heuristic(start, goal), 0usize, start)));

    let dirs: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

    while let Some(Reverse((_, g, cur))) = open.pop() {
        if cur == goal {
            let mut path = vec![cur];
            let mut node = cur;
            while let Some(&p) = came_from.get(&node) {
                path.push(p);
                node = p;
            }
            path.reverse();
            return Some(path);
        }
        if g > *g_score.get(&cur).unwrap_or(&usize::MAX) {
            continue;
        }
        for (dr, dc) in dirs {
            let nr = cur.0 as isize + dr;
            let nc = cur.1 as isize + dc;
            if nr < 0 || nc < 0 || nr >= rows as isize || nc >= cols as isize {
                continue;
            }
            let next = (nr as usize, nc as usize);
            if grid[next.0][next.1] == b'#' {
                continue;
            }
            let tent_g = g + 1;
            if tent_g < *g_score.get(&next).unwrap_or(&usize::MAX) {
                g_score.insert(next, tent_g);
                came_from.insert(next, cur);
                let f = tent_g + heuristic(next, goal);
                open.push(Reverse((f, tent_g, next)));
            }
        }
    }
    None
}

fn main() {
    let map_lines = [
        "S..#......",
        ".#.#.####.",
        ".#...#....",
        ".#####.##.",
        ".....#..#.",
        "###.##.##.",
        "......#..G",
    ];
    let mut grid: Vec<Vec<u8>> = map_lines.iter().map(|l| l.as_bytes().to_vec()).collect();
    let mut start = (0, 0);
    let mut goal = (0, 0);
    for (r, row) in grid.iter().enumerate() {
        for (c, &ch) in row.iter().enumerate() {
            if ch == b'S' { start = (r, c); }
            if ch == b'G' { goal = (r, c); }
        }
    }

    let path = astar(&grid, start, goal).expect("path must exist");
    println!("path length = {}", path.len() - 1);
    for &(r, c) in &path {
        if grid[r][c] == b'.' {
            grid[r][c] = b'*';
        }
    }
    for row in &grid {
        println!("{}", std::str::from_utf8(row).unwrap());
    }
}
