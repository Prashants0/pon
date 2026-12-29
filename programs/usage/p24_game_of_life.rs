struct Grid {
    w: usize,
    h: usize,
    cells: Vec<bool>,
}

impl Grid {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, cells: vec![false; w * h] }
    }

    fn set(&mut self, x: usize, y: usize, alive: bool) {
        self.cells[y * self.w + x] = alive;
    }

    fn get(&self, x: isize, y: isize) -> bool {
        let wx = x.rem_euclid(self.w as isize) as usize;
        let wy = y.rem_euclid(self.h as isize) as usize;
        self.cells[wy * self.w + wx]
    }

    fn neighbors(&self, x: usize, y: usize) -> u8 {
        let mut count = 0u8;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                if self.get(x as isize + dx, y as isize + dy) {
                    count += 1;
                }
            }
        }
        count
    }

    fn step(&self) -> Self {
        let mut next = Self::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let alive = self.cells[y * self.w + x];
                let n = self.neighbors(x, y);
                let stays = match (alive, n) {
                    (true, 2 | 3) => true,
                    (false, 3) => true,
                    _ => false,
                };
                next.set(x, y, stays);
            }
        }
        next
    }

    fn population(&self) -> usize {
        self.cells.iter().filter(|&&b| b).count()
    }

    fn hash_state(&self) -> u64 {
        let mut h: u64 = 14695981039346656037;
        for &c in &self.cells {
            h ^= c as u64;
            h = h.wrapping_mul(1099511628211);
        }
        h
    }
}

fn main() {
    let mut g = Grid::new(20, 20);
    // R-pentomino at center
    for (dx, dy) in [(1, 0), (2, 0), (0, 1), (1, 1), (1, 2)] {
        g.set(9 + dx, 9 + dy, true);
    }
    // Glider at top-left
    for (dx, dy) in [(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)] {
        g.set(1 + dx, 1 + dy, true);
    }

    let mut pops = Vec::new();
    for step in 0..=40 {
        if step % 10 == 0 {
            pops.push((step, g.population(), g.hash_state()));
        }
        g = g.step();
    }
    for (step, pop, h) in pops {
        println!("gen={step:2} pop={pop:3} hash={h:016x}");
    }
}
