struct Summary {
    n: usize,
    mean: f64,
    std_dev: f64,
    q1: f64,
    median: f64,
    q3: f64,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let idx = p * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

fn summarize(data: &[f64]) -> Summary {
    let n = data.len();
    let mean = data.iter().sum::<f64>() / n as f64;
    let var = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    let mut sorted = data.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    Summary {
        n,
        mean,
        std_dev: var.sqrt(),
        q1: percentile(&sorted, 0.25),
        median: percentile(&sorted, 0.50),
        q3: percentile(&sorted, 0.75),
    }
}

struct OlsResult {
    slope: f64,
    intercept: f64,
    r_squared: f64,
    rmse: f64,
}

fn ols_regression(xs: &[f64], ys: &[f64]) -> OlsResult {
    assert_eq!(xs.len(), ys.len());
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;

    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut syy = 0.0;
    for (&x, &y) in xs.iter().zip(ys) {
        let dx = x - mx;
        let dy = y - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }

    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let ss_res: f64 = xs
        .iter()
        .zip(ys)
        .map(|(&x, &y)| {
            let pred = slope * x + intercept;
            (y - pred).powi(2)
        })
        .sum();
    let r_squared = 1.0 - ss_res / syy;
    let rmse = (ss_res / n).sqrt();
    OlsResult { slope, intercept, r_squared, rmse }
}

fn main() {
    let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
    let ys = [2.3, 4.1, 6.2, 7.8, 10.4, 12.1, 13.9, 16.2, 18.0, 20.3];

    let sx = summarize(&xs);
    let sy = summarize(&ys);
    let fit = ols_regression(&xs, &ys);

    println!("X: n={} mean={:.3} sd={:.3} q1={:.3} med={:.3} q3={:.3}", sx.n, sx.mean, sx.std_dev, sx.q1, sx.median, sx.q3);
    println!("Y: n={} mean={:.3} sd={:.3} q1={:.3} med={:.3} q3={:.3}", sy.n, sy.mean, sy.std_dev, sy.q1, sy.median, sy.q3);
    println!(
        "OLS: y = {:.4}x + {:.4}, R^2={:.6}, RMSE={:.4}",
        fit.slope, fit.intercept, fit.r_squared, fit.rmse
    );
}
