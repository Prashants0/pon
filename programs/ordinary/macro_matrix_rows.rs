//! Matrices: `matrix!` with rows, sizes in the type, and tests over sizes.
use std::ops::{Index, IndexMut, Mul};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix<const R: usize, const C: usize>([[f64; C]; R]);

macro_rules! matrix {
    ($([$($x:expr),+ $(,)?]),+ $(,)?) => { Matrix([$([$(f64::from($x)),+]),+]) };
    ($($($x:literal)+);+ $(;)?) => { Matrix([$([$($x as f64),+]),+]) };
    ($r:literal x $c:literal => |$i:ident, $j:ident| $e:expr) => {{
        let mut m = Matrix::<$r, $c>::zero();
        for $i in 0..$r { for $j in 0..$c { m[($i, $j)] = $e; } }
        m
    }};
}

impl<const R: usize, const C: usize> Matrix<R, C> {
    pub const fn zero() -> Self { Matrix([[0.0; C]; R]) }
    pub fn transpose(&self) -> Matrix<C, R> {
        let mut m = Matrix::zero();
        for i in 0..R { for j in 0..C { m.0[j][i] = self.0[i][j]; } }
        m
    }
    pub fn show(&self) -> String {
        self.0.iter().map(|r| r.iter().map(|x| format!("{x:6.2}")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
    }
}
impl<const N: usize> Matrix<N, N> {
    pub fn identity() -> Self { let mut m = Self::zero(); for i in 0..N { m[(i, i)] = 1.0; } m }
    pub fn trace(&self) -> f64 { (0..N).map(|i| self[(i, i)]).sum() }
    pub fn pow(self, n: u32) -> Self { (0..n).fold(Self::identity(), |a, _| a * self) }
    pub fn determinant(&self) -> f64 {
        let mut a = self.0;
        let mut d = 1.0;
        for i in 0..N {
            let Some(p) = (i..N).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())) else { return d };
            if a[p][i] == 0.0 { return 0.0; }
            if p != i { a.swap(p, i); d = -d; }
            d *= a[i][i];
            for r in i + 1..N {
                let f = a[r][i] / a[i][i];
                for c in i..N { let x = a[i][c]; a[r][c] -= f * x; }
            }
        }
        d
    }
}
impl<const R: usize, const C: usize> Index<(usize, usize)> for Matrix<R, C> {
    type Output = f64;
    fn index(&self, (i, j): (usize, usize)) -> &f64 { &self.0[i][j] }
}
impl<const R: usize, const C: usize> IndexMut<(usize, usize)> for Matrix<R, C> {
    fn index_mut(&mut self, (i, j): (usize, usize)) -> &mut f64 { &mut self.0[i][j] }
}
impl<const R: usize, const C: usize, const D: usize> Mul<Matrix<C, D>> for Matrix<R, C> {
    type Output = Matrix<R, D>;
    fn mul(self, o: Matrix<C, D>) -> Matrix<R, D> {
        let mut m = Matrix::zero();
        for i in 0..R { for j in 0..D { m[(i, j)] = (0..C).map(|k| self[(i, k)] * o[(k, j)]).sum(); } }
        m
    }
}

macro_rules! aliases { ($($name:ident = $r:tt x $c:tt),* $(,)?) => { $(pub type $name = Matrix<$r, $c>;)* }; }
aliases! { M2 = 2 x 2, M3 = 3 x 3, Row3 = 1 x 3, Col3 = 3 x 1 }

fn main() {
    let a: M2 = matrix![[1, 1], [1, 0]];
    println!("{}\n", a.pow(10).show());
    let b = matrix![1 2 3; 4 5 6];
    println!("{}\n", (b * b.transpose()).show());
    println!("{:?}", b.transpose()[(2, 1)]);
    let r: Row3 = matrix![[1.5, 2.5f32, 3u8]];
    let c: Col3 = r.transpose();
    println!("{:?} {}", r * c, (c * r).trace());
    let h = matrix!(3 x 3 => |i, j| 1.0 / (i + j + 1) as f64);
    println!("{}\n{:.6}", h.show(), h.determinant());
    println!("{}", matrix![2 0 0; 0 0 3; 0 1 0].determinant());
    println!("{}", M3::identity() == M3::identity().pow(3));
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! for_sizes {
        ($($n:literal => $name:ident),*) => { $(
            #[test]
            fn $name() {
                let i = Matrix::<$n, $n>::identity();
                assert_eq!(i * i, i);
                assert_eq!(i.trace(), $n as f64);
                assert_eq!(i.determinant(), 1.0, "for {}", $n);
            }
        )* };
    }
    for_sizes!(1 => one, 2 => two, 3 => three, 8 => eight);
}
