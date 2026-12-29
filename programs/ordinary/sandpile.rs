#[derive(Clone, PartialEq, Eq)]
struct Grid {
    size: usize,
    cells: Vec<i64>,
}
impl Grid {
    fn new(size: usize) -> Self {
        assert!(size > 0);
        Self {
            size,
            cells: vec![0; size * size],
        }
    }
    fn sample(size: usize, seed: i64) -> Self {
        let mut result = Self::new(size);
        let mut state = seed;
        for cell in &mut result.cells {
            state = (state * 48271) % 2147483647;
            *cell = state % 17;
        }
        result
    }
    fn get(&self, x: usize, y: usize) -> i64 {
        self.cells[y * self.size + x]
    }
    fn set(&mut self, x: usize, y: usize, v: i64) {
        self.cells[y * self.size + x] = v;
    }
    fn transpose(&self) -> Self {
        let mut t = Self::new(self.size);
        for y in 0..self.size {
            for x in 0..self.size {
                t.set(y, x, self.get(x, y));
            }
        }
        t
    }
    fn transform(&self) -> Self {
        let n = self.size;
        let mut result = Self::new(n);

        for i in 0..n * n {
            result.cells[i] = self.cells[i] % 5;
        }
        let mut queue = std::collections::VecDeque::new();
        for i in 0..n * n {
            if result.cells[i] >= 4 {
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let amount = result.cells[i] / 4;
            result.cells[i] %= 4;
            let x = i % n;
            let y = i / n;
            let mut send = |j: usize| {
                let old = result.cells[j];
                result.cells[j] += amount;
                if old < 4 && result.cells[j] >= 4 {
                    queue.push_back(j);
                }
            };
            if x > 0 {
                send(i - 1)
            }
            if x + 1 < n {
                send(i + 1)
            }
            if y > 0 {
                send(i - n)
            }
            if y + 1 < n {
                send(i + n)
            }
        }
        result
    }
    fn summary(&self) {
        let mut sum = 0;
        let mut diagonal = 0;
        let mut min = self.cells[0];
        let mut max = min;
        for i in 0..self.size {
            diagonal += self.get(i, i);
            for j in 0..self.size {
                let v = self.get(i, j);
                min = min.min(v);
                max = max.max(v);
                sum += v;
            }
        }
        println!(
            "{} square, range {min}..{max}, sum {sum}, trace {diagonal}",
            self.size
        );
    }
    fn preview(&self, limit: usize) {
        for y in 0..self.size.min(limit) {
            for x in 0..self.size.min(limit) {
                print!("{:5}", self.get(x, y));
            }
            println!();
        }
    }
}
fn main() {
    for n in [5, 37, 180] {
        let base = Grid::sample(n, 12345);
        let result = base.transform();
        result.summary();
        result.preview(4);
        let other = base.transpose().transform();
        other.summary();
        if other.transpose() == result {
            println!("commutes with transpose");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners() {
        let mut g = Grid::new(5);
        g.set(4, 0, 9);
        g.set(0, 4, 7);
        assert_eq!(g.get(4, 0), 9);
        assert_eq!(g.get(0, 4), 7);
        assert_eq!(g.transpose().get(0, 4), 9);
    }
    #[test]
    fn reproducible() {
        let a = Grid::sample(6, 45);
        let b = Grid::sample(6, 45);
        assert!(a == b);
        assert!(a.transform() == b.transform());
    }
    #[test]
    fn dimensions() {
        for n in 1..8 {
            let g = Grid::sample(n, 1);
            assert_eq!(g.transform().cells.len(), n * n);
            assert!(g.transpose().transpose() == g);
        }
    }
    #[test]
    fn independent() {
        let mut g = Grid::new(2);
        let before = g.transform();
        let copy = g.clone();
        g.set(0, 0, 8);
        assert!(copy.transform() == before);
        assert!(g != copy);
    }

    #[test]
    fn blank_grid() {
        let grid = Grid::new(4);
        assert_eq!(grid.cells.len(), 16);
        assert!(grid.cells.iter().all(|x| *x == 0));
        assert!(grid == grid.transpose());
    }

    #[test]
    fn distinct_seeds() {
        let a = Grid::sample(7, 2);
        let b = Grid::sample(7, 3);
        assert!(a != b);
        for v in a.cells {
            assert!(v >= 0);
            assert!(v < 17);
        }
    }
}
