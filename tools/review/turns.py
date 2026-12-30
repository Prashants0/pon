"""turns.py PON SEED COUNT JOBS SECONDS: loops whose numbers swap places, by rustc -O and by Pon --release and without it"""
import sys, os, random, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from runner import run
def gen(R):
    n = R.choice([2, 3, 4, 4, 5, 6, 8]); v = 'abcdefgh'[:n]; ty = R.choice(['f64', 'f64', 'f32']); ops = R.choice(['+', '+', '+-', '+-*'])
    def one(i):
        s = f'{R.choice("pq")} {R.choice(ops)} {R.choice(v)}' if R.random() < .7 else f'{R.choice(v)} {R.choice(ops)} {R.choice("pq")}'
        if R.random() < .5: s += f' {R.choice("+-")} {i}.0'
        return s
    half = lambda: '        (' + ', '.join(v) + ') = (' + ', '.join(one(i) for i in range(n)) + ');\n'
    return (f'fn run(p: {ty}, q: {ty}, n: usize) -> {ty} {{\n    let ({", ".join("mut " + x for x in v)}) = ({", ".join(f"p * {i + 2}.0" for i in range(n))});\n    for _ in 0..n {{\n'
        + ''.join(half() for _ in range(R.choice([1, 2, 2, 3]))) + '    }\n    ' + ' + '.join(f'{x} * {i + 1}.0' for i, x in enumerate(v)) + '\n}\n'
        + 'fn main() { let n = std::env::args().count(); for k in 0..6 { println!("{:x} {:x}", run(n as ' + ty + ', 0.5, k).to_bits(), run(2.0, 0.25, n + k).to_bits()); } }\n')
if __name__ == '__main__':
    P, seed, count, jobs, secs = os.path.abspath(sys.argv[1]), *map(int, sys.argv[2:6]); D = tempfile.mkdtemp(); end = time.time() + secs; tally = {}
    def look(s):
        if time.time() > end: return []
        t = gen(random.Random(s)); f = f'{D}/{s}.rs'; open(f, 'w').write(t); out = []
        a = run(['rustc', '--edition', '2024', '-Awarnings', '-O', f, '-o', f'{D}/{s}.r'], 120)
        if a[0]: return [('RUSTC', s, a[2][:200])]
        w = run([f'{D}/{s}.r'])
        for m in (['--release'], []):
            b = run([P, 'build', '--no-daemon', *m, f, '-o', f'{D}/{s}.p'], 20); how = 'release' if m else 'debug'
            if b[0]: out.append((how + ' NOT BUILT', s, b[2][:200])); continue
            g = run([f'{D}/{s}.p'], 20); out.append((how + (' right' if g[:2] == w[:2] else ' DIFFERENT'), s, b''))
        for e in 'rs', 'r', 'p':
            if os.path.exists(f'{D}/{s}.{e}'): os.remove(f'{D}/{s}.{e}')
        return out
    for r in ThreadPoolExecutor(jobs).map(look, range(seed, seed + count)):
        for k, s, e in r:
            tally[k] = tally.get(k, 0) + 1
            if 'right' not in k and tally[k] < 12: print(k, s, e, flush=True)
    print('TURNS', tally)
