use std::fmt;
use std::iter::Sum;
use std::ops::{Add, Index, IndexMut, Mul, MulAssign, Neg, Sub};

trait Number: Copy + Default + PartialEq + PartialOrd + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Neg<Output = Self> + Sum + fmt::Debug { const ONE: Self; }
impl Number for f64 { const ONE: f64 = 1.0; }
impl Number for i64 { const ONE: i64 = 1; }

#[derive(Clone, PartialEq, Debug)]
struct Matrix<T> { rows: usize, cols: usize, data: Vec<T> }

impl<T: Number> Matrix<T> {
    fn zeros(rows: usize, cols: usize) -> Self { Self { rows, cols, data: vec![T::default(); rows * cols] } }
    fn identity(n: usize) -> Self { let mut m = Self::zeros(n, n); (0..n).for_each(|i| m[(i, i)] = T::ONE); m }
    fn from_rows<const R: usize, const C: usize>(rows: [[T; C]; R]) -> Self { Matrix { rows: R, cols: C, data: rows.into_iter().flatten().collect() } }
    fn row(&self, r: usize) -> &[T] { &self.data[r * self.cols..][..self.cols] }
    fn col(&self, c: usize) -> impl Iterator<Item = T> + '_ { self.data.iter().skip(c).step_by(self.cols).copied() }
    fn transpose(&self) -> Self { Matrix { rows: self.cols, cols: self.rows, data: (0..self.cols).flat_map(|c| self.col(c)).collect() } }
    fn map<U, F: Fn(T) -> U>(&self, f: F) -> Matrix<U> { Matrix { rows: self.rows, cols: self.cols, data: self.data.iter().map(|&x| f(x)).collect() } }
    fn swap_rows(&mut self, a: usize, b: usize) {
        if a == b { return }
        let (lo, hi) = (a.min(b), a.max(b));
        let (head, tail) = self.data.split_at_mut(hi * self.cols);
        head[lo * self.cols..(lo + 1) * self.cols].swap_with_slice(&mut tail[..self.cols]);
    }
    fn trace(&self) -> T { (0..self.rows.min(self.cols)).map(|i| self[(i, i)]).sum() }
    fn pow(&self, mut n: u32) -> Self {
        let (mut base, mut out) = (self.clone(), Self::identity(self.rows));
        while n > 0 { if n & 1 == 1 { out = &out * &base; } base = &base * &base; n >>= 1; }
        out
    }
}
impl<T> Index<(usize, usize)> for Matrix<T> { type Output = T; fn index(&self, (r, c): (usize, usize)) -> &T { assert!(c < self.cols, "column {c} of {}", self.cols); &self.data[r * self.cols + c] } }
impl<T> IndexMut<(usize, usize)> for Matrix<T> { fn index_mut(&mut self, (r, c): (usize, usize)) -> &mut T { &mut self.data[r * self.cols + c] } }
impl<'a, T: Number> Mul<&'a Matrix<T>> for &'a Matrix<T> {
    type Output = Matrix<T>;
    fn mul(self, o: &Matrix<T>) -> Matrix<T> {
        assert_eq!(self.cols, o.rows);
        let mut m = Matrix::zeros(self.rows, o.cols);
        for r in 0..self.rows { for c in 0..o.cols { m[(r, c)] = self.row(r).iter().zip(o.col(c)).map(|(&a, b)| a * b).sum(); } }
        m
    }
}
impl<T: Number> Add for Matrix<T> { type Output = Self; fn add(mut self, o: Self) -> Self { self.data.iter_mut().zip(o.data).for_each(|(a, b)| *a = *a + b); self } }
impl<T: Number> MulAssign<T> for Matrix<T> { fn mul_assign(&mut self, k: T) { for x in self.data.iter_mut() { *x = *x * k } } }
impl<T: fmt::Display> fmt::Display for Matrix<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = f.width().unwrap_or(6);
        for (i, row) in self.data.chunks_exact(self.cols).enumerate() {
            if i > 0 { writeln!(f)? }
            f.write_str("[")?;
            for (j, x) in row.iter().enumerate() {
                if j > 0 { f.write_str(" ")? }
                if let Some(p) = f.precision() { write!(f, "{x:>width$.p$}")? } else { write!(f, "{x:>width$}")? }
            }
            f.write_str("]")?;
        }
        Ok(())
    }
}
impl Matrix<f64> {
    fn solve(&self, b: &[f64]) -> Option<Vec<f64>> {
        let n = self.rows;
        let mut m = Matrix::zeros(n, n + 1);
        for r in 0..n { m.data[r * (n + 1)..][..n].copy_from_slice(self.row(r)); m[(r, n)] = b[r]; }
        for i in 0..n {
            let pivot = (i..n).max_by(|&a, &b| m[(a, i)].abs().total_cmp(&m[(b, i)].abs()))?;
            if m[(pivot, i)].abs() < 1e-12 { return None }
            m.swap_rows(i, pivot);
            for r in i + 1..n {
                let k = m[(r, i)] / m[(i, i)];
                for c in i..=n { let x = m[(i, c)]; m[(r, c)] -= k * x; }
            }
        }
        let mut x = vec![0.0; n];
        for i in (0..n).rev() { x[i] = (m[(i, n)] - (i + 1..n).map(|j| m[(i, j)] * x[j]).sum::<f64>()) / m[(i, i)]; }
        Some(x)
    }
    fn det(&self) -> f64 {
        let (mut m, mut det) = (self.clone(), 1.0);
        for i in 0..m.rows {
            let Some(p) = (i..m.rows).find(|&r| m[(r, i)].abs() > 1e-12) else { return 0.0 };
            if p != i { m.swap_rows(p, i); det = -det; }
            det *= m[(i, i)];
            for r in i + 1..m.rows { let k = m[(r, i)] / m[(i, i)]; for c in i..m.cols { let x = m[(i, c)]; m[(r, c)] -= x * k; } }
        }
        det
    }
    fn norm(&self) -> f64 { self.data.iter().map(|x| x * x).sum::<f64>().sqrt() }
}

fn main() {
    let a = Matrix::from_rows([[2.0, 1.0, -1.0], [-3.0, -1.0, 2.0], [-2.0, 1.0, 2.0]]);
    println!("{a:7.2}\n{:.1}", a.transpose());
    println!("det {} trace {} norm {:.6}", a.det().round(), a.trace(), a.norm());
    let x = a.solve(&[8.0, -11.0, -3.0]).expect("it has a solution");
    println!("{:?}", x.iter().map(|v| (v * 1e6).round() / 1e6).collect::<Vec<_>>());
    println!("{:?}", Matrix::from_rows([[1.0, 2.0], [2.0, 4.0]]).solve(&[1.0, 2.0]));
    let fib = Matrix::from_rows([[1i64, 1], [1, 0]]);
    println!("{}", fib.pow(50));
    println!("{:?}", (1..=10).map(|n| fib.pow(n)[(0, 1)]).collect::<Vec<_>>());
    let mut s = Matrix::<i64>::identity(3) + Matrix { rows: 3, cols: 3, data: (1..=9).collect() };
    s *= -2;
    println!("{s:4}\n{:?}", s.map(|x| x % 3 == 0).data);
    let hist = s.data.iter().fold(std::collections::BTreeMap::new(), |mut m, x| { *m.entry(x.rem_euclid(4)).or_insert(0u8) += 1; m });
    println!("{hist:?}");
    let rot = |deg: f64| { let (s, c) = deg.to_radians().sin_cos(); Matrix::from_rows([[c, -s], [s, c]]) };
    let r = (0..12).map(|_| rot(30.0)).reduce(|a, b| &a * &b).unwrap();
    println!("{:.3} {}", r.map(|x| x + 0.0), (r.trace() - 2.0).abs() < 1e-9);
    let max = a.data.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let at = a.data.iter().position(|&x| x == max).map(|i| (i / a.cols, i % a.cols));
    println!("{max} at {at:?}, sorted {:?}", { let mut d = a.data.clone(); d.sort_by(|x, y| y.partial_cmp(x).unwrap()); d.dedup(); d });
}
