//! Linear equations by Gaussian elimination, and matrix multiplication.

use std::fmt;
use std::ops::{Index, IndexMut, Mul};

const EPSILON: f64 = 1e-10;

#[derive(Debug, Clone, PartialEq)]
struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl Matrix {
    fn zeros(rows: usize, cols: usize) -> Self {
        Self { rows, cols, data: vec![0.0; rows * cols] }
    }

    fn from_rows<const R: usize, const C: usize>(rows: [[f64; C]; R]) -> Self {
        Self { rows: R, cols: C, data: rows.into_iter().flatten().collect() }
    }

    fn column(values: &[f64]) -> Self {
        Self { rows: values.len(), cols: 1, data: values.to_vec() }
    }

    fn swap_rows(&mut self, a: usize, b: usize) {
        for col in 0..self.cols {
            self.data.swap(a * self.cols + col, b * self.cols + col);
        }
    }
}

impl Index<(usize, usize)> for Matrix {
    type Output = f64;

    fn index(&self, (row, col): (usize, usize)) -> &f64 {
        &self.data[row * self.cols + col]
    }
}

impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (row, col): (usize, usize)) -> &mut f64 {
        &mut self.data[row * self.cols + col]
    }
}

impl Mul for &Matrix {
    type Output = Matrix;

    fn mul(self, other: &Matrix) -> Matrix {
        assert_eq!(self.cols, other.rows, "the sizes do not fit");
        let mut result = Matrix::zeros(self.rows, other.cols);
        for i in 0..self.rows {
            for j in 0..other.cols {
                result[(i, j)] = (0..self.cols).map(|k| self[(i, k)] * other[(k, j)]).sum();
            }
        }
        result
    }
}

impl fmt::Display for Matrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in self.data.chunks(self.cols) {
            let cells: Vec<String> = row.iter().map(|x| format!("{x:>8.3}")).collect();
            writeln!(f, "  [{} ]", cells.join(""))?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum Solution {
    Unique(Vec<f64>),
    Infinite { free_variables: usize },
    None,
}

fn solve(a: &Matrix, b: &[f64]) -> Solution {
    assert_eq!(a.rows, b.len(), "one right-hand value is needed for each row");
    let n = a.cols;
    let mut m = Matrix::zeros(a.rows, n + 1);
    for row in 0..a.rows {
        for col in 0..n {
            m[(row, col)] = a[(row, col)];
        }
        m[(row, n)] = b[row];
    }

    let mut rank = 0;
    for col in 0..n {
        // The largest value in the column keeps rounding errors small.
        let Some(pivot) =
            (rank..m.rows).max_by(|&x, &y| m[(x, col)].abs().total_cmp(&m[(y, col)].abs()))
        else {
            break;
        };
        if m[(pivot, col)].abs() < EPSILON {
            continue;
        }
        m.swap_rows(rank, pivot);
        for row in (0..m.rows).filter(|&row| row != rank) {
            let factor = m[(row, col)] / m[(rank, col)];
            for k in col..=n {
                m[(row, k)] -= factor * m[(rank, k)];
            }
        }
        rank += 1;
    }

    if (rank..m.rows).any(|row| m[(row, n)].abs() > EPSILON) {
        Solution::None
    } else if rank < n {
        Solution::Infinite { free_variables: n - rank }
    } else {
        Solution::Unique((0..n).map(|i| m[(i, n)] / m[(i, i)]).collect())
    }
}

fn report(title: &str, a: &Matrix, b: &[f64]) {
    print!("{title}: ");
    match solve(a, b) {
        Solution::Unique(x) => {
            let values: Vec<String> = x.iter().map(|v| format!("{v:.3}")).collect();
            let product = a * &Matrix::column(&x);
            let error = product.data.iter().zip(b).map(|(p, q)| (p - q).abs()).fold(0.0, f64::max);
            let check = if error < 1e-9 { "check passed" } else { "check FAILED" };
            println!("x = ({}), {check}", values.join(", "));
        }
        Solution::Infinite { free_variables } => {
            println!("infinitely many solutions, {free_variables} free variable(s)");
        }
        Solution::None => println!("no solution"),
    }
}

fn main() {
    let a = Matrix::from_rows([[2.0, 1.0, -1.0], [-3.0, -1.0, 2.0], [-2.0, 1.0, 2.0]]);
    let needs_swap = Matrix::from_rows([[0.0, 2.0, 1.0], [1.0, -2.0, -3.0], [-1.0, 1.0, 2.0]]);
    let singular = Matrix::from_rows([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
    let wide = Matrix::from_rows([[1.0, 0.5], [0.0, -2.0], [3.0, 1.0]]);

    println!("A =\n{a}");
    println!("A * A =\n{}", &a * &a);
    println!("A * W (3x3 times 3x2) =\n{}", &a * &wide);

    report("Regular system   ", &a, &[8.0, -11.0, -3.0]);
    report("Zero on diagonal ", &needs_swap, &[-8.0, 0.0, 3.0]);
    report("Dependent rows   ", &singular, &[6.0, 15.0, 24.0]);
    report("Contradiction    ", &singular, &[6.0, 15.0, 25.0]);
    report("More rows than x ", &wide, &[2.0, -4.0, 5.0]);
}
