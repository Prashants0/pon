#[derive(Debug, PartialEq, Eq)]
enum DiffOp<'a> {
    Keep(&'a str),
    Remove(&'a str),
    Add(&'a str),
}

fn lcs_diff<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<DiffOp<'a>> {
    let m = old.len();
    let n = new.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];

    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m && j < n {
        if old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(DiffOp::Remove(old[i]));
            i += 1;
        } else {
            ops.push(DiffOp::Add(new[j]));
            j += 1;
        }
    }
    while i < m {
        ops.push(DiffOp::Remove(old[i]));
        i += 1;
    }
    while j < n {
        ops.push(DiffOp::Add(new[j]));
        j += 1;
    }
    ops
}

fn levenshtein(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut cur = vec![0usize; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[bv.len()]
}

fn main() {
    let before = [
        "fn main() {",
        "    let x = 10;",
        "    let y = 20;",
        "    println!(\"{}\", x + y);",
        "}",
    ];
    let after = [
        "fn main() {",
        "    let x = 10;",
        "    let y = 25;",
        "    let z = x + y;",
        "    println!(\"sum={}\", z);",
        "}",
    ];

    let diff = lcs_diff(&before, &after);
    let mut adds = 0;
    let mut dels = 0;
    for op in &diff {
        match op {
            DiffOp::Keep(s) => println!("  {s}"),
            DiffOp::Remove(s) => {
                dels += 1;
                println!("- {s}");
            }
            DiffOp::Add(s) => {
                adds += 1;
                println!("+ {s}");
            }
        }
    }
    println!("summary: +{adds} -{dels}");
    println!("edit_dist('kitten','sitting')={}", levenshtein("kitten", "sitting"));
    println!("edit_dist('algorithm','logarithm')={}", levenshtein("algorithm", "logarithm"));
}
