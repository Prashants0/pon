const EPS: f64 = 1e-9;

#[derive(Clone)]
struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl Matrix {
    fn from_rows(rows: &[&[f64]]) -> Self {
        let (r, c) = (rows.len(), rows[0].len());
        let mut data = Vec::with_capacity(r * c);
        for row in rows {
            assert_eq!(row.len(), c);
            data.extend_from_slice(row);
        }
        Self { rows: r, cols: c, data }
    }

    fn get(&self, r: usize, c: usize) -> f64 {
        self.data[r * self.cols + c]
    }

    fn multiply(&self, rhs: &Matrix) -> Matrix {
        assert_eq!(self.cols, rhs.rows);
        let mut out = vec![0.0; self.rows * rhs.cols];
        for i in 0..self.rows {
            for k in 0..self.cols {
                let a = self.get(i, k);
                for j in 0..rhs.cols {
                    out[i * rhs.cols + j] += a * rhs.get(k, j);
                }
            }
        }
        Matrix { rows: self.rows, cols: rhs.cols, data: out }
    }

    fn mul_vec(&self, v: &[f64]) -> Vec<f64> {
        assert_eq!(self.cols, v.len());
        (0..self.rows)
            .map(|i| (0..self.cols).map(|j| self.get(i, j) * v[j]).sum())
            .collect()
    }
}

enum SolveError {
    NoSolution,
    InfinitelyMany,
}

fn solve(a: &Matrix, b: &[f64]) -> Result<Vec<f64>, SolveError> {
    let n = a.rows;
    assert_eq!(a.cols, n);
    assert_eq!(b.len(), n);

    let mut aug: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| a.get(i, j)).chain([b[i]]).collect())
        .collect();

    let mut pivot_row = 0;
    for col in 0..n {
        let best = (pivot_row..n)
            .max_by(|&r1, &r2| aug[r1][col].abs().total_cmp(&aug[r2][col].abs()))
            .unwrap();
        if aug[best][col].abs() < EPS {
            continue;
        }
        aug.swap(pivot_row, best);
        let pivot = aug[pivot_row][col];
        for r in (pivot_row + 1)..n {
            let factor = aug[r][col] / pivot;
            for c in col..=n {
                aug[r][c] -= factor * aug[pivot_row][c];
            }
        }
        pivot_row += 1;
    }

    if pivot_row < n {
        if aug[pivot_row..n].iter().any(|row| row[n].abs() > EPS) {
            return Err(SolveError::NoSolution);
        }
        return Err(SolveError::InfinitelyMany);
    }

    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let sum: f64 = ((i + 1)..n).map(|j| aug[i][j] * x[j]).sum();
        x[i] = (aug[i][n] - sum) / aug[i][i];
    }
    Ok(x)
}

fn fmt_vec(v: &[f64]) -> String {
    let parts: Vec<String> = v.iter().map(|x| format!("{x:.3}")).collect();
    format!("[{}]", parts.join(", "))
}

fn report_system(label: &str, a: &Matrix, b: &[f64]) {
    print!("{label}: ");
    match solve(a, b) {
        Ok(x) => {
            let check = a.mul_vec(&x);
            println!("unique solution x = {}", fmt_vec(&x));
            println!("  verify A * x = {} (target b = {})", fmt_vec(&check), fmt_vec(b));
        }
        Err(SolveError::NoSolution) => println!("no single solution (inconsistent)"),
        Err(SolveError::InfinitelyMany) => println!("no single solution (infinitely many)"),
    }
}

fn main() {
    let a1 = Matrix::from_rows(&[&[0.0, 2.0, 1.0], &[1.0, -2.0, -3.0], &[-1.0, 1.0, 2.0]]);
    let a2 = Matrix::from_rows(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0], &[1.0, 1.0, 1.0]]);

    println!("Linear Systems (Gaussian Elimination with Partial Pivoting)");
    report_system("System 1 (pivoted)", &a1, &[-8.0, 0.0, 3.0]);
    report_system("System 2", &a2, &[6.0, 15.0, 3.0]);
    report_system("System 3", &a2, &[6.0, 12.0, 3.0]);

    let m1 = Matrix::from_rows(&[&[2.0, -1.0, 3.0], &[0.0, 4.0, 1.0]]);
    let m2 = Matrix::from_rows(&[&[1.0, 5.0], &[-2.0, 0.0], &[3.0, 2.0]]);
    let prod = m1.multiply(&m2);

    println!("\nMatrix Product (2x3) * (3x2) -> ({}x{}):", prod.rows, prod.cols);
    for r in 0..prod.rows {
        let row: Vec<f64> = (0..prod.cols).map(|c| prod.get(r, c)).collect();
        println!("  {}", fmt_vec(&row));
    }
}
