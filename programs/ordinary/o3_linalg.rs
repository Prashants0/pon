//! Matrices with sizes in their types: products, LU decomposition, solving, inverse, least squares.
use std::fmt;
use std::ops::{Add, Index, IndexMut, Mul, Sub};

#[derive(Clone, Copy, PartialEq)]
struct Matrix<const R: usize, const C: usize> {
    data: [[f64; C]; R],
}

type Vector<const N: usize> = Matrix<N, 1>;

impl<const R: usize, const C: usize> Default for Matrix<R, C> {
    fn default() -> Self {
        Matrix { data: [[0.0; C]; R] }
    }
}

impl<const R: usize, const C: usize> From<[[f64; C]; R]> for Matrix<R, C> {
    fn from(data: [[f64; C]; R]) -> Self {
        Matrix { data }
    }
}

impl<const R: usize, const C: usize> Index<(usize, usize)> for Matrix<R, C> {
    type Output = f64;
    fn index(&self, (r, c): (usize, usize)) -> &f64 {
        &self.data[r][c]
    }
}

impl<const R: usize, const C: usize> IndexMut<(usize, usize)> for Matrix<R, C> {
    fn index_mut(&mut self, (r, c): (usize, usize)) -> &mut f64 {
        &mut self.data[r][c]
    }
}

impl<const R: usize, const C: usize> Matrix<R, C> {
    fn from_fn(f: impl Fn(usize, usize) -> f64) -> Self {
        Matrix { data: std::array::from_fn(|r| std::array::from_fn(|c| f(r, c))) }
    }

    fn transpose(&self) -> Matrix<C, R> {
        Matrix::from_fn(|r, c| self.data[c][r])
    }

    fn map(&self, f: impl Fn(f64) -> f64) -> Self {
        Matrix { data: self.data.map(|row| row.map(&f)) }
    }

    fn norm(&self) -> f64 {
        self.data.iter().flatten().map(|x| x * x).sum::<f64>().sqrt()
    }

    fn max_abs(&self) -> f64 {
        self.data.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
    }
}

impl<const R: usize, const K: usize, const C: usize> Mul<Matrix<K, C>> for Matrix<R, K> {
    type Output = Matrix<R, C>;
    fn mul(self, rhs: Matrix<K, C>) -> Matrix<R, C> {
        Matrix::from_fn(|r, c| (0..K).map(|k| self.data[r][k] * rhs.data[k][c]).sum())
    }
}

impl<const R: usize, const C: usize> Mul<f64> for Matrix<R, C> {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        self.map(|x| x * rhs)
    }
}

impl<const R: usize, const C: usize> Add for Matrix<R, C> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Matrix::from_fn(|r, c| self.data[r][c] + rhs.data[r][c])
    }
}

impl<const R: usize, const C: usize> Sub for Matrix<R, C> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Matrix::from_fn(|r, c| self.data[r][c] - rhs.data[r][c])
    }
}

impl<const R: usize, const C: usize> fmt::Display for Matrix<R, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let precision = f.precision().unwrap_or(2);
        let cells: Vec<Vec<String>> = self
            .data
            .iter()
            .map(|row| row.iter().map(|&x| format!("{:.precision$}", if x == 0.0 { 0.0 } else { x })).collect())
            .collect();
        let width = cells.iter().flatten().map(String::len).max().unwrap_or(0);
        for (i, row) in cells.iter().enumerate() {
            let (open, close) = match (i, R) {
                (_, 1) => ('[', ']'),
                (0, _) => ('/', '\\'),
                (i, _) if i == R - 1 => ('\\', '/'),
                _ => ('|', '|'),
            };
            write!(f, "{open}")?;
            for cell in row {
                write!(f, " {cell:>width$}")?;
            }
            writeln!(f, " {close}")?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum LinalgError {
    Singular { pivot: usize },
}

struct Lu<const N: usize> {
    lu: Matrix<N, N>,
    permutation: [usize; N],
    swaps: usize,
}

impl<const N: usize> Matrix<N, N> {
    fn identity() -> Self {
        Self::from_fn(|r, c| if r == c { 1.0 } else { 0.0 })
    }

    fn trace(&self) -> f64 {
        (0..N).map(|i| self[(i, i)]).sum()
    }

    fn lu(&self) -> Result<Lu<N>, LinalgError> {
        let mut lu = *self;
        let mut permutation: [usize; N] = std::array::from_fn(|i| i);
        let mut swaps = 0;
        for k in 0..N {
            let pivot_row = (k..N).max_by(|&a, &b| lu[(a, k)].abs().total_cmp(&lu[(b, k)].abs())).unwrap();
            if lu[(pivot_row, k)].abs() < 1e-12 {
                return Err(LinalgError::Singular { pivot: k });
            }
            if pivot_row != k {
                lu.data.swap(pivot_row, k);
                permutation.swap(pivot_row, k);
                swaps += 1;
            }
            for r in k + 1..N {
                lu[(r, k)] /= lu[(k, k)];
                for c in k + 1..N {
                    lu[(r, c)] -= lu[(r, k)] * lu[(k, c)];
                }
            }
        }
        Ok(Lu { lu, permutation, swaps })
    }

    fn determinant(&self) -> f64 {
        match self.lu() {
            Ok(lu) => (0..N).map(|i| lu.lu[(i, i)]).product::<f64>() * if lu.swaps % 2 == 0 { 1.0 } else { -1.0 },
            Err(_) => 0.0,
        }
    }

    fn inverse(&self) -> Result<Self, LinalgError> {
        let lu = self.lu()?;
        let mut inverse = Self::default();
        for c in 0..N {
            let column = lu.solve(&Vector::from_fn(|r, _| if r == c { 1.0 } else { 0.0 }));
            for r in 0..N {
                inverse[(r, c)] = column[(r, 0)];
            }
        }
        Ok(inverse)
    }

    fn pow(&self, exponent: u32) -> Self {
        match exponent {
            0 => Self::identity(),
            e if e % 2 == 0 => {
                let half = self.pow(e / 2);
                half * half
            }
            e => *self * self.pow(e - 1),
        }
    }
}

impl<const N: usize> Lu<N> {
    fn solve(&self, b: &Vector<N>) -> Vector<N> {
        let mut x = Vector::<N>::from_fn(|r, _| b[(self.permutation[r], 0)]);
        for r in 0..N {
            for c in 0..r {
                x[(r, 0)] -= self.lu[(r, c)] * x[(c, 0)];
            }
        }
        for r in (0..N).rev() {
            for c in r + 1..N {
                x[(r, 0)] -= self.lu[(r, c)] * x[(c, 0)];
            }
            x[(r, 0)] /= self.lu[(r, r)];
        }
        x
    }
}

/// Fits `y = c0 + c1*x + c2*x^2` through the points, by the normal equations.
fn fit_parabola<const N: usize>(points: &[(f64, f64); N]) -> Result<Vector<3>, LinalgError> {
    let a: Matrix<N, 3> = Matrix::from_fn(|r, c| points[r].0.powi(c as i32));
    let y: Vector<N> = Matrix::from_fn(|r, _| points[r].1);
    let at = a.transpose();
    Ok((at * a).lu()?.solve(&(at * y)))
}

fn main() {
    let a = Matrix::from([[2.0, 1.0, -1.0], [-3.0, -1.0, 2.0], [-2.0, 1.0, 2.0]]);
    let b = Vector::from([[8.0], [-11.0], [-3.0]]);
    print!("A =\n{a}b^T = {}", b.transpose());
    let x = a.lu().unwrap().solve(&b);
    print!("x^T = {:.4}", x.transpose());
    println!("residual below 1e-12: {}", (a * x - b).norm() < 1e-12);
    println!("det A = {:.4}, trace = {}", a.determinant(), a.trace());
    let inverse = a.inverse().unwrap();
    print!("A^-1 =\n{inverse:.3}");
    println!("A * A^-1 is the identity: {}", (a * inverse - Matrix::identity()).max_abs() < 1e-12);

    let wide: Matrix<2, 4> = Matrix::from_fn(|r, c| (r * 4 + c) as f64);
    let gram = wide * wide.transpose();
    print!("wide =\n{wide:.0}wide * wide^T =\n{gram:.0}");
    println!("det of wide^T * wide (4x4, rank 2): {}", (wide.transpose() * wide).determinant());

    let singular = Matrix::from([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
    println!("singular: {:?}, det {}", singular.inverse().err(), singular.determinant());

    let fibonacci = Matrix::from([[1.0, 1.0], [1.0, 0.0]]);
    print!("fib^30 =\n{:.0}", fibonacci.pow(30));
    let rotation = |deg: f64| Matrix::from([[deg.to_radians().cos(), -deg.to_radians().sin()], [deg.to_radians().sin(), deg.to_radians().cos()]]);
    let turned = rotation(30.0).pow(12);
    println!("twelve turns by 30 degrees give the identity: {}", (turned - Matrix::identity()).max_abs() < 1e-12);
    print!("rotation(90) * (1,0)^T = {:.1}", (rotation(90.0) * Vector::from([[1.0], [0.0]])).transpose());

    let hilbert: Matrix<6, 6> = Matrix::from_fn(|r, c| 1.0 / (r + c + 1) as f64);
    let h_inv = hilbert.inverse().unwrap();
    println!("hilbert(6): det {:.3e}, largest entry of the inverse {:.0}", hilbert.determinant(), h_inv.max_abs().round());
    println!("its inverse is right to 1e-6: {}", (hilbert * h_inv - Matrix::identity()).max_abs() < 1e-6);

    let points = [(-2.0, 9.1), (-1.0, 3.9), (0.0, 1.1), (1.0, 0.0), (2.0, 0.9), (3.0, 4.2), (4.0, 8.8)];
    let coefficients = fit_parabola(&points).unwrap();
    print!("parabola c0 c1 c2 = {:.3}", coefficients.transpose());
    let error: f64 = points.iter().map(|&(x, y)| (coefficients[(0, 0)] + coefficients[(1, 0)] * x + coefficients[(2, 0)] * x * x - y).powi(2)).sum();
    println!("squared error {error:.4}");
    let line = [(1.0, 1.0), (1.0, 2.0), (1.0, 3.0)];
    println!("all points at x = 1: {:?}", fit_parabola(&line).map(|v| v[(0, 0)]));
    let scaled = (Matrix::<2, 2>::identity() * 3.0 + Matrix::from([[0.0, 1.0], [1.0, 0.0]])).map(f64::sqrt);
    print!("{scaled:.3}");
}
