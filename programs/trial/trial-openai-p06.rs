type Matrix = [[f64; 3]; 3];
type Vector = [f64; 3];

fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn dot(a: Vector, b: Vector) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

enum Solution {
    Unique(Vector),
    Inconsistent,
    Underdetermined,
}

fn solve(mut a: Matrix, mut b: Vector) -> Solution {
    const EPS: f64 = 1e-10;
    let mut rank = 0;
    for col in 0..3 {
        let pivot = (rank..3)
            .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
            .unwrap();
        if a[pivot][col].abs() < EPS {
            continue;
        }
        a.swap(rank, pivot);
        b.swap(rank, pivot);

        let divisor = a[rank][col];
        for value in &mut a[rank] {
            *value /= divisor;
        }
        b[rank] /= divisor;

        for row in 0..3 {
            if row == rank {
                continue;
            }
            let factor = a[row][col];
            for j in col..3 {
                a[row][j] -= factor * a[rank][j];
            }
            b[row] -= factor * b[rank];
        }
        rank += 1;
    }
    if b[rank..].iter().any(|x| x.abs() >= EPS) {
        Solution::Inconsistent
    } else if rank < 3 {
        Solution::Underdetermined
    } else {
        Solution::Unique(b)
    }
}

fn main() {
    let a = [[0., 2., 1.], [1., 1., 0.], [2., 0., 3.]];
    let b = [[1., 2., 3.], [2., 4., 6.], [0., 1., 1.]];
    println!("A times B");
    for row in multiply(a, b) {
        println!("{row:?}");
    }
    for (matrix, rhs) in [(a, [7., 3., 11.]), (b, [6., 12., 2.]), (b, [6., 13., 2.])] {
        println!("Right side {rhs:?}");
        match solve(matrix, rhs) {
            Solution::Unique(x) => {
                println!("x = {x:.4?}");
                println!("Check: {:?}", matrix.map(|row| dot(row, x)));
            }
            Solution::Inconsistent => println!("No solution"),
            Solution::Underdetermined => println!("Infinitely many solutions"),
        }
    }
}
