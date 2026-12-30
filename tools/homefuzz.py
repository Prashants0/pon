"""homefuzz.py PON FILES [SEED]: random functions that keep more numbers than there are registers, read from and written to
arrays and structs on the stack, by Pon and by rustc. show SEED prints one."""
import os, random, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
class G:
    def __init__(s, r): s.r, s.n, s.f, s.u = r, 0, [], []
    def new(s, kind):
        s.n += 1
        return f'{kind}{s.n}'
    def place(s, k):
        return f"{s.r.choice('aab')}.{k}[{s.r.randrange(8)}]" if s.r.random() < 0.9 else f"{s.r.choice('ab')}.{'x' if k == 'f' else 'y'}"
    def fl(s): return s.r.choice(s.f) if s.r.random() < 0.6 else s.r.choice(s.f[-4:])
    def ui(s): return s.r.choice(s.u) if s.r.random() < 0.6 else s.r.choice(s.u[-4:])
    def fx(s):
        r = s.r; k = r.random()
        if k < 0.35: return s.place('f')
        if k < 0.75: return f"{s.fl()} {r.choice('+-*')} {s.fl()}"
        if k < 0.9: return f"{s.place('f')} {r.choice('+-*')} {s.fl()}"
        if k < 0.95: return f"({s.fl()}).abs().sqrt()"
        return f"{s.ui()} as f64 * 0.001"
    def ux(s):
        r = s.r; k = r.random()
        if k < 0.35: return s.place('g')
        if k < 0.6: return f"{s.ui()} {r.choice('^&|')} {s.ui()}"
        if k < 0.85: return f"{s.ui()}.{r.choice(['wrapping_add', 'wrapping_sub', 'wrapping_mul'])}({s.ui()})"
        if k < 0.93: return f"{s.place('g')}.wrapping_add({s.ui()})"
        return f"({s.fl()} * 100.0) as u64"
    def line(s, depth, out):
        r = s.r; k = r.random(); pad = '    ' * (depth + 1); add = lambda t: out.append(pad + t)
        if k < 0.30: x = s.fx(); v = s.new('f'); add(f'let {v} = {x};'); s.f.append(v)
        elif k < 0.45: x = s.ux(); v = s.new('u'); add(f'let {v} = {x};'); s.u.append(v)
        elif k < 0.55: add(f"{s.place('f')} = {s.fl()};")
        elif k < 0.60: add(f"{s.place('g')} = {s.ui()};")
        elif k < 0.67: add(f"{s.place('f')} {r.choice('+-')}= {s.fx()};")
        elif k < 0.70: add(f"{s.place('g')} = {s.ux()};")
        elif k < 0.76:
            c, w = r.randrange(7), r.choice('ab'); x, y, m = s.fl(), s.fl(), r.choice('+-*')
            for i in (0, 1): add(f"{w}.f[{c + i}] = {[x, y][i]} {m} {w if r.random() < 0.7 else r.choice('ab')}.f[{c + i}];")
        elif k < 0.79: add(f"{r.choice('ab')}.f[{s.ui()} as usize & 7] = {s.fl()};")
        elif k < 0.81: add(f"{r.choice('ab')}.g[{s.ui()} as usize & 7] = {s.ui()};")
        elif k < 0.84: x = f"{r.choice('ab')}.f[{s.ui()} as usize & 7]"; v = s.new('f'); add(f'let {v} = {x};'); s.f.append(v)
        elif k < 0.86: add(f"poke(&mut {r.choice('ab')}, {r.randrange(8)}, {s.fl()});")
        elif k < 0.875: add(r.choice(['a = b;', 'b = a;', 'std::mem::swap(&mut a, &mut b);']))
        elif k < 0.89: add(f'h.push({s.fl()});')
        elif depth < 2:
            nf, nu = len(s.f), len(s.u)
            if r.random() < 0.5: add(f"if {s.fl()} < {s.fl()} {{")
            else: v = s.new('i'); add(f'for {v} in 0..{r.choice([1, 2, 5])}u64 {{'); s.u.append(v)
            for _ in range(r.randrange(2, 9)): s.line(depth + 1, out)
            add('}'); del s.f[nf:]; del s.u[nu:]
def function(r, n):
    g = G(r); out = []
    for i in range(r.choice([2, 6, 14, 16])): out.append(f'    let f{100 + i} = a.f[{i % 8}] + {i}.5;' if i > 7 else f'    let f{100 + i} = {r.choice("ab")}.f[{i}];'); g.f.append(f'f{100 + i}')
    for i in range(r.choice([2, 6, 12])): out.append(f'    let u{100 + i} = {r.choice("ab")}.g[{i % 8}];'); g.u.append(f'u{100 + i}')
    for _ in range(r.choice([12, 30, 60, 90])): g.line(0, out)
    ends = [f'    h.push({v});' for v in g.f] + [f'    h.push({v} as f64);' for v in g.u]
    if r.random() < 0.5: ends = ['    let mut e = 0.5;'] + [f'    e = e * 0.75 + {v};' for v in g.f] + [f'    let e2 = {" ^ ".join(g.u)};', '    h.push(e); h.push(e2 as f64);']
    return f"""#[inline(never)] fn work{n}(s: &S, t: &S, h: &mut Vec<f64>) -> (S, S) {{
    let mut a = *s; let mut b = *t;
{chr(10).join(out + ends)}
    (a, b)
}}
fn run{n}() {{
    for k in 0..3u64 {{
        let mut h: Vec<f64> = Vec::new();
        let (a, b) = work{n}(&start(k), &start(k * 7 + 3), &mut h);
        for x in &h {{ show(*x); }}
        for q in [a, b] {{ for x in q.f {{ show(x); }} for x in q.g {{ print!("{{x:x}} "); }} show(q.x); print!("{{}} ", q.y); }}
        println!();
    }}
}}"""
def program(seed):
    r = random.Random(seed)
    return '\n'.join(['#[derive(Clone, Copy)] struct S { f: [f64; 8], g: [u64; 8], x: f64, y: u64 }',
        '#[inline(never)] fn poke(s: &mut S, k: usize, v: f64) { s.f[k] = v; s.g[k] ^= 5; }',
        '#[inline(never)] fn start(k: u64) -> S { let mut s = S { f: [0.0; 8], g: [0; 8], x: k as f64 * 0.5 + 0.1, y: k + 9 }; for i in 0..8u64 { s.f[i as usize] = (i * 3 + k) as f64 * 0.37 - 1.0; s.g[i as usize] = (i + k).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 7; } s }',
        'fn show(x: f64) { if x.is_nan() { print!("nan "); } else { print!("{:x} ", x.to_bits()); } }'] + [function(r, i) for i in range(N)]
        + ['fn main() {'] + [f'    println!("{i}"); run{i}();' for i in range(N)] + ['}'])
N = 25
def one(seed):
    with tempfile.TemporaryDirectory() as d:
        src = f'{d}/p.rs'
        open(src, 'w').write(program(seed))
        a = subprocess.run(['rustc', '--edition', '2024', '-O', '-Awarnings', src, '-o', f'{d}/r'], capture_output=True, text=True)
        if a.returncode: return seed, 'rustc refuses: ' + a.stderr[:900]
        want = subprocess.run([f'{d}/r'], capture_output=True, text=True)
        for mode in (['--release'], []):
            b = subprocess.run([PON, 'build', '--no-daemon', *mode, src, '-o', f'{d}/p'], capture_output=True, text=True)
            if b.returncode: return seed, f'pon {mode} refuses: ' + b.stderr[:900]
            got = subprocess.run([f'{d}/p'], capture_output=True, text=True)
            if (got.returncode, got.stdout) != (want.returncode, want.stdout):
                w, g = want.stdout.split('\n'), got.stdout.split('\n')
                at = next((i for i, (x, y) in enumerate(zip(w, g)) if x != y), -1)
                f = next((l for l in reversed(w[:at + 1]) if l.isdigit()), '?')
                return seed, f'{mode} DIFFERENT in run{f} (exit {got.returncode}, {want.returncode}):\n{w[at][:300]}\n{g[at][:300]}'
    return seed, ''
if __name__ == '__main__':
    if sys.argv[1] == 'show': print(program(int(sys.argv[2]))); sys.exit()
    PON, FILES, SEED = os.path.abspath(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 1
    with ThreadPoolExecutor(int(os.environ.get('JOBS', os.cpu_count()))) as pool: found = [x for x in pool.map(one, range(SEED, SEED + FILES)) if x[1]]
    for s, m in found[:8]: print('seed', s, m)
    if found:
        seed, m = found[0]
        n = re.search(r'run(\d+) ', m)
        if n: print(re.search(rf'#\[inline.never.\] fn work{n[1]}\(.*?(?=\nfn run)', program(seed), re.S)[0])
    print(FILES * N, 'functions with many numbers,', len(found), 'files are wrong')
    sys.exit(bool(found))
