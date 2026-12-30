"""few.py PON OUT MODE(r|d): from how many cases on a table is worth it. For made programs with a `match` of so many cases, in an order that
nobody can guess and in one that repeats, and for real ones. The best of many runs by turns, in ns per number, or against no tables."""
import os, subprocess as sp, sys, time
pon, out, mode = os.path.abspath(sys.argv[1]), sys.argv[2], sys.argv[3]
os.makedirs(out, exist_ok=True)
N = 1 << 22
MADE = '''fn step(op: u8, a: u64, b: u64) -> u64 {
    match op { %s _ => a }
}
fn main() {
    let regular = std::env::args().nth(1).is_some_and(|a| a == "p");
    let mut x = 12345u32;
    let code: Vec<u8> = (0..65536u32).map(|i| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); if regular { (i * 7 %% 23 %% %d) as u8 } else { ((x >> 16) %% %d) as u8 } }).collect();
    let (mut a, mut b) = (1u64, 7u64);
    for r in 0..%d { for &op in &code { let c = step(op, a, b); b = a ^ r; a = c } }
    println!("{a} {b}");
}
'''
ARMS = ['a.wrapping_add(b)', 'a.wrapping_sub(b)', 'a ^ b', 'a.wrapping_mul(3)', 'b.rotate_left(5)', 'a | b', 'a & !b', '!a', 'a >> 1', 'b.wrapping_mul(a)', 'a.rotate_right(9) ^ 5', 'b.wrapping_sub(a)', '(a << 3) ^ b', 'b >> 2', 'a.wrapping_add(77)', 'b ^ 0x55']
def build(src, to, few):
    c = ['rustc', '--edition', '2024', '-Awarnings', *(['-O'] if mode == 'r' else []), '--crate-name', 'x', src, '-o', to] if few is None else [pon, 'build', '--no-daemon', *(['--release'] if mode == 'r' else []), src, '-o', to]
    r = sp.run(c, capture_output=True, text=True, env={**os.environ, 'PON_FEW': str(few)})
    if r.returncode: print('not built', to, r.stderr[:300])
    return os.path.abspath(to)
def race(bins, args, secs):
    best, seen, end, k = [9e9] * len(bins), set(), time.time() + secs, 0
    while time.time() < end or k < 5:
        k += 1
        for i, b in enumerate(bins):
            t = time.perf_counter()
            r = sp.run([b, *args], stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL)
            best[i] = min(best[i], time.perf_counter() - t); seen.add(r.stdout)
    return best, '' if len(seen) == 1 else '  DIFFERENT'
print(f'== {mode}: ns per number: tree, table, rustc')
for k in (4, 5, 6, 8, 10, 12, 16, 20, 32):
    f = f'{out}/c{k}.rs'
    arms = ' '.join(f'{i} => {ARMS[i]},' if i < 16 else f'{i} => {{ let a = a ^ {i}; {ARMS[i % 16]} }}' for i in range(k))
    open(f, 'w').write(MADE % (arms, k, k, N // 65536))
    bins = [build(f, f'{out}/c{k}.{mode}.{w}', w) for w in (9999, 4, None)]
    line = f'k={k:2}'
    for name, a in (('random', 'r'), ('regular', 'p')):
        best, odd = race(bins, [a], 2.0)
        line += f'   {name:7} ' + ' '.join(f'{b / N * 1e9:6.2f}' for b in best) + odd
    print(line, flush=True)
FEWS = (9999, 4, 6, 8, 12, 16, 24)
print('== real programs, against no tables; from so many parts on:', *FEWS[1:], '| none again | rustc')
for f in ['programs/large/%s.rs' % n for n in ('vm', 'lang', 'chess', 'regex', 'sql', 'deflate')] + ['crates/pon_fuzz/bench/%s.pon' % n for n in ('scanner', 'machine', 'keywords')]:
    n = os.path.basename(f).rsplit('.', 1)[0]
    bins = [build(f, f'{out}/{n}.{mode}.{i}', w) for i, w in enumerate((*FEWS, 9999, None))]
    code = [open(b, 'rb').read() for b in bins]
    # Those that are the same need not run twice, but for the last one without a table, which shows how sure this is.
    first = [next(j for j in range(i + 1) if code[j] == code[i]) if i < len(FEWS) else i for i in range(len(bins))]
    use = sorted(set(first))
    best, odd = race([bins[i] for i in use], [], 1.0 * len(use))
    best = dict(zip(use, best))
    print(f'{n:9} {best[0] * 1e3:8.2f} ms ' + ' '.join('  same' if first[i] == 0 else f'{best[first[i]] / best[0]:6.3f}' for i in range(1, len(bins))) + odd, flush=True)
