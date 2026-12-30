"""cons.py PON OUT: a `match` that chooses one of k constants: without a table of them, with it, rustc; ns per number; random and regular order."""
import os, subprocess as sp, sys, time
pon, out = os.path.abspath(sys.argv[1]), sys.argv[2]
os.makedirs(out, exist_ok=True)
N, MODE = 1 << 23, sys.argv[3] if len(sys.argv) > 3 else 'all'
KINDS = {
 # What comes out is added up, is waited for by the next step, or decides where to go.
 'sum': ('u8', 'fn pick(op: u8) -> u64 { match op { %s _ => 0 } }', 'for &op in &code { a = a.wrapping_add(pick(op)) }'),
 'chain': ('u8', 'fn pick(op: u8) -> u64 { match op { %s _ => 0 } }', 'let mut i = 0usize; for _ in 0..code.len() { let v = pick(code[i]); a = a.wrapping_add(v); i = (i + v as usize) & 65535 }'),
 'branch': ('u8', 'fn pick(op: u8) -> u64 { match op { %s _ => 0 } }', 'for &op in &code { if pick(op) > 300 { println!("no") } a ^= pick(op) << 3 }'),
}
def build(src, to, env):
    c = ['rustc', '--edition', '2024', '-Awarnings', '-O', '--crate-name', 'x', src, '-o', to] if env is None else [pon, 'build', '--no-daemon', '--release', src, '-o', to]
    r = sp.run(c, capture_output=True, text=True, env={**os.environ, **(env or {})})
    if r.returncode: print('not built', to, r.stderr[:300])
    return os.path.abspath(to)
for kind, (ty, fn, loop) in KINDS.items():
    for k in (3, 4, 5, 6, 8, 12, 20):
        vals = [(i * 37 + 11) % 97 * (1 if i % 3 else 3) for i in range(k)]
        f = f'{out}/{kind}{k}.rs'
        open(f, 'w').write((fn % ' '.join(f'{i} => {v},' for i, v in enumerate(vals))) + '''
fn main() {
    let regular = std::env::args().nth(1).is_some_and(|a| a == "p");
    let mut x = 12345u32;
    let code: Vec<u8> = (0..65536u32).map(|i| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); if regular { (i * 7 %% 23 %% %d) as u8 } else { ((x >> 16) %% %d) as u8 } }).collect();
    let mut a = 1u64;
    for _ in 0..%d { %s }
    println!("{a}");
}
''' % (k + 1, k + 1, N // 65536, loop))
        bins = [build(f, f'{out}/{kind}{k}.{i}', e) for i, e in enumerate(({'PON_LOOK': '99'}, {'PON_LOOK': '3'}, None))]
        for b in bins: sp.run([b, 'r'], stdout=sp.PIPE)
        line = f'{kind:6} k={k:2}'
        for name, a in (('random', 'r'), ('regular', 'p')):
            best, seen, end = [9e9] * 3, set(), time.time() + 0.7
            n = 0
            while time.time() < end or n < 5:
                n += 1
                for i, b in enumerate(bins):
                    t = time.perf_counter(); r = sp.run([b, a], stdout=sp.PIPE); best[i] = min(best[i], time.perf_counter() - t); seen.add(r.stdout)
            line += f'   {name:7} ' + ' '.join(f'{b / N * 1e9:5.2f}' for b in best) + ('' if len(seen) == 1 else '  DIFFERENT')
        print(line, flush=True)
