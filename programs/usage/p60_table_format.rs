struct BenchRow {
    name: &'static str,
    iters: u64,
    ns_per_op: f64,
    alloc_bytes: u64,
    baseline_ns: f64,
}

impl BenchRow {
    fn speedup(&self) -> f64 {
        self.baseline_ns / self.ns_per_op
    }

    fn ops_per_sec(&self) -> f64 {
        1e9 / self.ns_per_op
    }
}

fn render_table(rows: &[BenchRow]) -> String {
    let mut out = String::new();
    let sep = "+------------------+----------+------------+------------+----------+-----------+";
    out.push_str(sep);
    out.push('\n');
    out.push_str(&format!(
        "| {:<16} | {:>8} | {:>10} | {:>10} | {:>8} | {:>9} |\n",
        "Benchmark", "Iters", "ns/op", "Mops/s", "Alloc B", "Speedup"
    ));
    out.push_str(sep);
    out.push('\n');

    let mut geom_log_sum = 0.0f64;
    let mut total_alloc = 0u64;
    for r in rows {
        let sp = r.speedup();
        geom_log_sum += sp.ln();
        total_alloc += r.alloc_bytes;
        out.push_str(&format!(
            "| {:<16} | {:>8} | {:>10.2} | {:>10.3} | {:>8} | {:>+8.2}x |\n",
            r.name,
            r.iters,
            r.ns_per_op,
            r.ops_per_sec() / 1e6,
            r.alloc_bytes,
            sp
        ));
    }
    out.push_str(sep);
    out.push('\n');

    let geomean = (geom_log_sum / rows.len() as f64).exp();
    out.push_str(&format!(
        "geomean speedup: {geomean:.3}x | total alloc: {total_alloc} B ({total_alloc:#x})\n"
    ));
    out
}

fn main() {
    let rows = [
        BenchRow { name: "lex_tokens", iters: 50_000, ns_per_op: 412.5, alloc_bytes: 1024, baseline_ns: 620.0 },
        BenchRow { name: "parse_expr", iters: 25_000, ns_per_op: 890.25, alloc_bytes: 4096, baseline_ns: 1120.0 },
        BenchRow { name: "dijkstra_1k", iters: 1_000, ns_per_op: 15_420.0, alloc_bytes: 32768, baseline_ns: 18_200.0 },
        BenchRow { name: "matrix_mul_64", iters: 500, ns_per_op: 48_100.75, alloc_bytes: 65536, baseline_ns: 45_000.0 },
        BenchRow { name: "lru_lookup", iters: 200_000, ns_per_op: 24.8, alloc_bytes: 0, baseline_ns: 39.4 },
    ];
    print!("{}", render_table(&rows));
}
