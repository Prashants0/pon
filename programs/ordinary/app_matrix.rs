//! A dense matrix with operators, generic over the number type.
use std::fmt::{self, Debug, Display};
use std::iter::{Product, Sum};
use std::ops::{Add, AddAssign, Div, Index, IndexMut, Mul, Neg, Sub};

pub trait Number: Copy + Default + PartialEq + PartialOrd + Display + Debug
    + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self> + AddAssign + Sum + Product {
    const ONE: Self;
    fn abs(self) -> Self { if self < Self::default() { -self } else { self } }
}
impl Number for f64 { const ONE: Self = 1.0; }
impl Number for i64 { const ONE: Self = 1; }

#[derive(Clone, PartialEq, Debug)]
pub struct Matrix<T> { rows: usize, cols: usize, data: Vec<T> }

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum MatrixError { Shape { left: (usize, usize), right: (usize, usize) }, Singular }
impl Display for MatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MatrixError::Shape { left: (a, b), right: (c, d) } => write!(f, "{a}x{b} does not fit {c}x{d}"),
            MatrixError::Singular => write!(f, "matrix is singular"),
        }
    }
}

impl<T: Number> Matrix<T> {
    pub fn zero(rows: usize, cols: usize) -> Self { Matrix { rows, cols, data: vec![T::default(); rows * cols] } }
    pub fn identity(n: usize) -> Self { Self::from_fn(n, n, |r, c| if r == c { T::ONE } else { T::default() }) }
    pub fn from_fn(rows: usize, cols: usize, mut f: impl FnMut(usize, usize) -> T) -> Self {
        let data = (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))).map(|(r, c)| f(r, c)).collect();
        Matrix { rows, cols, data }
    }
    pub fn row(&self, r: usize) -> &[T] { &self.data[r * self.cols..][..self.cols] }
    pub fn rows(&self) -> std::slice::ChunksExact<'_, T> { self.data.chunks_exact(self.cols) }
    pub fn col(&self, c: usize) -> impl DoubleEndedIterator<Item = T> + '_ { self.data.iter().skip(c).step_by(self.cols).copied() }
    pub fn transpose(&self) -> Self { Self::from_fn(self.cols, self.rows, |r, c| self[(c, r)]) }
    pub fn try_mul(&self, other: &Self) -> Result<Self, MatrixError> {
        if self.cols != other.rows { return Err(MatrixError::Shape { left: (self.rows, self.cols), right: (other.rows, other.cols) }); }
        Ok(Self::from_fn(self.rows, other.cols, |r, c| self.row(r).iter().zip(other.col(c)).map(|(&a, b)| a * b).sum()))
    }
    pub fn pow(&self, mut n: u32) -> Self {
        let (mut base, mut out) = (self.clone(), Self::identity(self.rows));
        while n > 0 { if n & 1 == 1 { out = &out * &base; } base = &base * &base; n >>= 1; }
        out
    }
    fn swap_rows(&mut self, a: usize, b: usize) {
        if a == b { return }
        let (lo, hi) = (a.min(b), a.max(b));
        let (top, bottom) = self.data.split_at_mut(hi * self.cols);
        top[lo * self.cols..(lo + 1) * self.cols].swap_with_slice(&mut bottom[..self.cols]);
    }
}
impl Matrix<f64> {
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, MatrixError> {
        let n = self.rows;
        let mut m = Matrix::from_fn(n, n + 1, |r, c| if c == n { b[r] } else { self[(r, c)] });
        for i in 0..n {
            let pivot = (i..n).max_by(|&a, &b| m[(a, i)].abs().total_cmp(&m[(b, i)].abs())).unwrap();
            if m[(pivot, i)].abs() < 1e-12 { return Err(MatrixError::Singular) }
            m.swap_rows(i, pivot);
            for r in i + 1..n {
                let k = m[(r, i)] / m[(i, i)];
                for c in i..=n { let v = m[(i, c)]; m[(r, c)] -= k * v; }
            }
        }
        let mut x = vec![0.0; n];
        for i in (0..n).rev() {
            let known: f64 = (i + 1..n).map(|j| m[(i, j)] * x[j]).sum();
            x[i] = (m[(i, n)] - known) / m[(i, i)];
        }
        Ok(x)
    }
}
impl<T> Index<(usize, usize)> for Matrix<T> { type Output = T; fn index(&self, (r, c): (usize, usize)) -> &T { &self.data[r * self.cols + c] } }
impl<T> IndexMut<(usize, usize)> for Matrix<T> { fn index_mut(&mut self, (r, c): (usize, usize)) -> &mut T { &mut self.data[r * self.cols + c] } }
impl<'a, T: Number> Mul<&'a Matrix<T>> for &'a Matrix<T> { type Output = Matrix<T>; fn mul(self, o: &Matrix<T>) -> Matrix<T> { self.try_mul(o).unwrap() } }
impl<T: Number> Mul<T> for Matrix<T> { type Output = Self; fn mul(mut self, k: T) -> Self { self.data.iter_mut().for_each(|x| *x = *x * k); self } }
impl<T: Number> Add for Matrix<T> {
    type Output = Matrix<T>;
    fn add(self, o: Self) -> Self {
        assert_eq!((self.rows, self.cols), (o.rows, o.cols), "shapes differ");
        Matrix { data: self.data.into_iter().zip(o.data).map(|(a, b)| a + b).collect(), ..self }
    }
}
impl<T: Number> Neg for Matrix<T> { type Output = Self; fn neg(self) -> Self { self * -T::ONE } }
impl<T: Display> Display for Matrix<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = f.width().unwrap_or(4);
        for row in self.data.chunks(self.cols) {
            f.write_str("[")?;
            for x in row {
                if let Some(p) = f.precision() { write!(f, "{x:>width$.p$}")?; } else { write!(f, "{x:>width$}")?; }
            }
            writeln!(f, " ]")?;
        }
        Ok(())
    }
}
impl<T: Number, const R: usize, const C: usize> From<[[T; C]; R]> for Matrix<T> {
    fn from(a: [[T; C]; R]) -> Self { Matrix { rows: R, cols: C, data: a.concat() } }
}

fn main() {
    let a = Matrix::from([[1i64, 2, 3], [4, 5, 6]]);
    let b = a.transpose();
    print!("{a}{b}{:3}", &a * &b);
    println!("{:?}", a.try_mul(&a).map_err(|e| e.to_string()));
    let fib = Matrix::from([[1i64, 1], [1, 0]]).pow(60);
    println!("fib(60) = {}", fib[(0, 1)]);
    print!("{}", -(a.clone() + a.clone()) * 10);
    let m = Matrix::from([[0.0, 2.0, 1.0], [1.0, -2.0, -3.0], [-1.0, 1.0, 2.0]]);
    print!("{m:7.2}");
    let x = m.solve(&[-8.0, 0.0, 3.0]).unwrap();
    println!("{:.3?}", x);
    println!("{:?}", Matrix::from([[1.0, 2.0], [2.0, 4.0]]).solve(&[1.0, 2.0]));
    let sums: Vec<i64> = a.rows().map(|r| r.iter().sum()).collect();
    println!("{sums:?} {:?} {}", a.col(1).rev().collect::<Vec<_>>(), a.rows().map(|r| r.iter().copied().product::<i64>()).max().unwrap());
    println!("{}", Matrix::<f64>::identity(2) == Matrix::from([[1.0, 0.0], [0.0, 1.0]]));
}
