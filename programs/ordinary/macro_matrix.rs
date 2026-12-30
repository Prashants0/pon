//! Many impls for tuples and arrays, minimum of any number of values, and a loop in words.
use std::fmt::Write;

trait Row {
    fn cells(&self) -> Vec<String>;
}

macro_rules! row_for_tuples {
    ($(($($t:ident $i:tt),+);)+) => {
        $(
            impl<$($t: ToString),+> Row for ($($t,)+) {
                fn cells(&self) -> Vec<String> {
                    vec![$(self.$i.to_string()),+]
                }
            }
        )+
    };
}

row_for_tuples! {
    (A 0);
    (A 0, B 1);
    (A 0, B 1, C 2);
    (A 0, B 1, C 2, D 3);
}

macro_rules! table {
    ($($head:literal),+ ; $($($cell:expr),+);+ $(;)?) => {{
        let head = vec![$($head.to_string()),+];
        let rows: Vec<Vec<String>> = vec![$(($($cell,)+).cells()),+];
        show(&head, &rows)
    }};
}

macro_rules! min {
    ($x:expr) => { $x };
    ($x:expr, $($rest:expr),+) => {{
        let (a, b) = ($x, min!($($rest),+));
        if a < b { a } else { b }
    }};
}
macro_rules! max {
    ($x:expr $(, $rest:expr)*) => {{
        let mut best = $x;
        $(if $rest > best { best = $rest; })*
        best
    }};
}

macro_rules! repeat {
    ($n:expr, $i:ident => $body:block) => {
        for $i in 0..$n $body
    };
    ($n:expr, $body:block) => {
        for _ in 0..$n $body
    };
}

fn show(head: &[String], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = head.iter().map(|h| h.len()).collect();
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = max!(*w, cell.len());
        }
    }
    let mut out = String::new();
    for row in std::iter::once(head).chain(rows.iter().map(|r| &r[..])) {
        repeat!(row.len(), i => {
            let _ = write!(out, "{:<1$} ", row[i], widths[i]);
        });
        out.truncate(out.trim_end().len());
        out.push('\n');
    }
    out
}

macro_rules! matrix {
    ($([$($x:expr),* $(,)?]),* $(,)?) => { [$([$($x as f64),*]),*] };
}

fn multiply<const N: usize, const M: usize, const K: usize>(a: &[[f64; M]; N], b: &[[f64; K]; M]) -> [[f64; K]; N] {
    let mut out = [[0.0; K]; N];
    repeat!(N, i => {
        repeat!(K, j => {
            repeat!(M, k => { out[i][j] += a[i][k] * b[k][j]; });
        });
    });
    out
}

fn main() {
    print!("{}", table!["name", "count", "price"; "nail", 20, 0.05; "screwdriver", 1, 12.5; "tape", 3u8, 2.0f32]);
    print!("{}", table!["n"; 1; 'x'; true]);
    println!("{} {} {}", min!(3), min!(4, 2, 9), min!(1.5, 0.5));
    println!("{} {}", max!(3, 8, 5), max!("b", "a"));
    let a = matrix![[1, 2], [3, 4], [5, 6]];
    let b = matrix![[1, 0, 2], [0, 1, 0.5]];
    println!("{:?}", multiply(&a, &b));
    let mut n = 1;
    repeat!(5, { n *= 3; });
    println!("{n} {:?}", (1, "two", 3.5, 'c').cells());
}
