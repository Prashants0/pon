// A matrix that is generic over its numbers: integers, fractions and floats share one implementation.
use std::fmt::{self, Debug, Display};
use std::ops::{Add, Index, IndexMut, Mul, Neg, Sub};

trait Number: Copy + PartialEq + Debug + Display + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Neg<Output = Self> {
    const ZERO: Self;
    const ONE: Self;
    /// `None` if there is no exact quotient.
    fn checked_div(self, by: Self) -> Option<Self>;
}

impl Number for i64 {
    const ZERO: Self = 0;
    const ONE: Self = 1;
    fn checked_div(self, by: Self) -> Option<Self> {
        if by != 0 && self % by == 0 { Some(self / by) } else { None }
    }
}

impl Number for f64 {
    const ZERO: Self = 0.0;
    const ONE: Self = 1.0;
    fn checked_div(self, by: Self) -> Option<Self> {
        if by == 0.0 { None } else { Some(self / by) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Frac {
    n: i64,
    d: i64,
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

impl Frac {
    fn new(n: i64, d: i64) -> Frac {
        assert!(d != 0, "denominator is zero");
        let g = gcd(n, d).max(1);
        let sign = if d < 0 { -1 } else { 1 };
        Frac { n: sign * n / g, d: sign * d / g }
    }
}

impl From<i64> for Frac {
    fn from(n: i64) -> Frac {
        Frac { n, d: 1 }
    }
}

impl Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.d == 1 { f.pad(&self.n.to_string()) } else { f.pad(&format!("{}/{}", self.n, self.d)) }
    }
}
impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }
}
impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        self + -o
    }
}
impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        Frac::new(self.n * o.n, self.d * o.d)
    }
}
impl Neg for Frac {
    type Output = Frac;
    fn neg(self) -> Frac {
        Frac { n: -self.n, d: self.d }
    }
}
impl Number for Frac {
    const ZERO: Self = Frac { n: 0, d: 1 };
    const ONE: Self = Frac { n: 1, d: 1 };
    fn checked_div(self, by: Self) -> Option<Self> {
        if by.n == 0 { None } else { Some(Frac::new(self.n * by.d, self.d * by.n)) }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Matrix<T> {
    rows: usize,
    cols: usize,
    cells: Vec<T>,
}

#[derive(Debug, PartialEq)]
enum MatrixError {
    Shape { left: (usize, usize), right: (usize, usize), op: &'static str },
    NotSquare(usize, usize),
    Singular,
    Ragged { row: usize },
}

impl Display for MatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MatrixError::Shape { left, right, op } => write!(f, "cannot {op} {}x{} and {}x{}", left.0, left.1, right.0, right.1),
            MatrixError::NotSquare(r, c) => write!(f, "a {r}x{c} matrix is not square"),
            MatrixError::Singular => f.write_str("the matrix has no inverse here"),
            MatrixError::Ragged { row } => write!(f, "row {row} has another length"),
        }
    }
}

impl<T> Index<(usize, usize)> for Matrix<T> {
    type Output = T;
    fn index(&self, (r, c): (usize, usize)) -> &T {
        &self.cells[r * self.cols + c]
    }
}
impl<T> IndexMut<(usize, usize)> for Matrix<T> {
    fn index_mut(&mut self, (r, c): (usize, usize)) -> &mut T {
        &mut self.cells[r * self.cols + c]
    }
}

impl<T: Number> Matrix<T> {
    fn from_rows<const C: usize>(rows: &[[T; C]]) -> Self {
        Matrix { rows: rows.len(), cols: C, cells: rows.iter().flatten().copied().collect() }
    }
    fn try_from_vecs(rows: Vec<Vec<T>>) -> Result<Self, MatrixError> {
        let cols = rows.first().map_or(0, Vec::len);
        if let Some(row) = rows.iter().position(|r| r.len() != cols) {
            return Err(MatrixError::Ragged { row });
        }
        Ok(Matrix { rows: rows.len(), cols, cells: rows.into_iter().flatten().collect() })
    }
    fn identity(n: usize) -> Self {
        let mut m = Matrix { rows: n, cols: n, cells: vec![T::ZERO; n * n] };
        for i in 0..n {
            m[(i, i)] = T::ONE;
        }
        m
    }
    fn map<U: Number>(&self, f: impl Fn(T) -> U) -> Matrix<U> {
        Matrix { rows: self.rows, cols: self.cols, cells: self.cells.iter().map(|&c| f(c)).collect() }
    }
    fn transpose(&self) -> Self {
        let mut t = Matrix { rows: self.cols, cols: self.rows, cells: Vec::with_capacity(self.cells.len()) };
        for c in 0..self.cols {
            for r in 0..self.rows {
                t.cells.push(self[(r, c)]);
            }
        }
        t
    }
    fn row(&self, r: usize) -> impl Iterator<Item = T> + '_ {
        self.cells[r * self.cols..(r + 1) * self.cols].iter().copied()
    }
    fn column(&self, c: usize) -> impl Iterator<Item = T> + '_ {
        (0..self.rows).map(move |r| self[(r, c)])
    }
    fn add(&self, other: &Self) -> Result<Self, MatrixError> {
        if (self.rows, self.cols) != (other.rows, other.cols) {
            return Err(MatrixError::Shape { left: (self.rows, self.cols), right: (other.rows, other.cols), op: "add" });
        }
        Ok(Matrix { rows: self.rows, cols: self.cols, cells: self.cells.iter().zip(&other.cells).map(|(&a, &b)| a + b).collect() })
    }
    fn mul(&self, other: &Self) -> Result<Self, MatrixError> {
        if self.cols != other.rows {
            return Err(MatrixError::Shape { left: (self.rows, self.cols), right: (other.rows, other.cols), op: "multiply" });
        }
        let mut cells = Vec::with_capacity(self.rows * other.cols);
        for r in 0..self.rows {
            for c in 0..other.cols {
                cells.push(self.row(r).zip(other.column(c)).fold(T::ZERO, |sum, (a, b)| sum + a * b));
            }
        }
        Ok(Matrix { rows: self.rows, cols: other.cols, cells })
    }
    fn swap_rows(&mut self, a: usize, b: usize) {
        for c in 0..self.cols {
            self.cells.swap(a * self.cols + c, b * self.cols + c);
        }
    }
    /// Gauss-Jordan elimination; gives the determinant and, if there is one, the inverse.
    fn invert(&self) -> Result<(T, Self), MatrixError> {
        if self.rows != self.cols {
            return Err(MatrixError::NotSquare(self.rows, self.cols));
        }
        let n = self.rows;
        let (mut a, mut inv, mut det) = (self.clone(), Self::identity(n), T::ONE);
        for col in 0..n {
            let pivot = (col..n).find(|&r| a[(r, col)] != T::ZERO).ok_or(MatrixError::Singular)?;
            if pivot != col {
                a.swap_rows(pivot, col);
                inv.swap_rows(pivot, col);
                det = -det;
            }
            let p = a[(col, col)];
            det = det * p;
            for c in 0..n {
                a[(col, c)] = a[(col, c)].checked_div(p).ok_or(MatrixError::Singular)?;
                inv[(col, c)] = inv[(col, c)].checked_div(p).ok_or(MatrixError::Singular)?;
            }
            for r in (0..n).filter(|&r| r != col) {
                let factor = a[(r, col)];
                for c in 0..n {
                    let (x, y) = (a[(col, c)], inv[(col, c)]);
                    a[(r, c)] = a[(r, c)] - factor * x;
                    inv[(r, c)] = inv[(r, c)] - factor * y;
                }
            }
        }
        Ok((det, inv))
    }
}

impl<T: Number> Display for Matrix<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texts: Vec<String> = self.cells.iter().map(|c| match f.precision() {
            Some(p) => format!("{c:.p$}"),
            None => c.to_string(),
        }).collect();
        let width = texts.iter().map(String::len).max().unwrap_or(1);
        for r in 0..self.rows {
            let row = &texts[r * self.cols..(r + 1) * self.cols];
            let line: Vec<String> = row.iter().map(|t| format!("{t:>width$}")).collect();
            writeln!(f, "[ {} ]", line.join("  "))?;
        }
        Ok(())
    }
}

fn report<T: Number>(name: &str, m: &Matrix<T>) {
    print!("{name} ({}x{}):\n{m}", m.rows, m.cols);
    match m.invert() {
        Ok((det, inv)) => {
            print!("  determinant {det}, inverse:\n{inv}");
            let check = m.mul(&inv).map(|p| p == Matrix::identity(m.rows));
            println!("  m * inverse is the identity: {check:?}");
        }
        Err(e) => println!("  no inverse: {e}"),
    }
}

fn main() {
    let a = Matrix::from_rows(&[[2i64, 1], [5, 3]]);
    report("a", &a);
    let b = Matrix::from_rows(&[[2i64, 0, 1], [1, 3, 2], [1, 1, 1]]);
    report("b over integers", &b);
    let bf = b.map(Frac::from);
    report("b over fractions", &bf);
    let c = Matrix::from_rows(&[[4.0, 7.0], [2.0, 6.0]]);
    report("c", &c);
    println!("c with one digit:\n{c:.1}");
    let singular = Matrix::from_rows(&[[1i64, 2], [2, 4]]).map(Frac::from);
    report("singular", &singular);
    let wide = Matrix::from_rows(&[[1i64, 2, 3], [4, 5, 6]]);
    report("wide", &wide);
    println!("transpose:\n{}", wide.transpose());
    println!("wide * transpose:\n{}", wide.mul(&wide.transpose()).unwrap());
    for result in [wide.mul(&wide), wide.add(&a), wide.add(&wide)] {
        match result {
            Ok(m) => print!("ok:\n{m}"),
            Err(e) => println!("error: {e}"),
        }
    }
    println!("{:?}", Matrix::try_from_vecs(vec![vec![1i64, 2], vec![3]]));
    let third = Frac::new(1, 3);
    let h = Matrix::try_from_vecs((1..=3).map(|r| (1..=3).map(|c| Frac::new(1, r + c - 1)).collect()).collect()).unwrap();
    report("hilbert", &h);
    println!("column sums: {:?}", (0..3).map(|c| h.column(c).fold(Frac::ZERO, |a, b| a + b).to_string()).collect::<Vec<_>>());
    println!("{:>6}|{:<6}|{:^7}|", third, third + third, Frac::new(6, -4));
}
